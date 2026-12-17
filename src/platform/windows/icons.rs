//! Win32 icon extraction behind [`IconExtractor`].
//!
//! * `exe`/`dll`/`ico`/... : `PrivateExtractIconsW` returns the best-matching size straight from
//!   the icon group, including 256 px PNG-compressed icons.
//! * everything else (folders, documents, `.url`, UWP shortcuts, fallbacks): the shell's system
//!   image list (`SHGetImageList`, extra-large 48 px or jumbo 256 px).
//!
//! `HICON` -> straight-alpha BGRA via `GetIconInfo` + `GetDIBits`. Runs on background threads.

use std::ffi::c_void;
use std::mem::size_of;
use std::path::Path;

use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, DeleteObject, GetDC, GetDIBits,
    GetObjectW, HGDIOBJ, ReleaseDC,
};
use windows::Win32::Storage::FileSystem::FILE_FLAGS_AND_ATTRIBUTES;
use windows::Win32::UI::Controls::{IImageList, ILD_TRANSPARENT};
use windows::Win32::UI::Shell::{SHFILEINFOW, SHGFI_SYSICONINDEX, SHGetFileInfoW, SHGetImageList};
use windows::Win32::UI::WindowsAndMessaging::{
    DestroyIcon, GetIconInfo, HICON, ICONINFO, PrivateExtractIconsW,
};
use windows::core::PCWSTR;

use super::process::ComGuard;
use crate::services::icon_cache::{IconBitmap, IconExtractor};
use crate::utils::to_wide;

/// Extractor used by the application.
#[derive(Clone, Copy, Debug, Default)]
pub struct WinIconExtractor;

impl IconExtractor for WinIconExtractor {
    fn extract(&self, path: &Path, index: i32, px: u32) -> Option<IconBitmap> {
        let _com = ComGuard::init();
        let has_icons = path.extension().and_then(|e| e.to_str()).is_some_and(|e| {
            ["exe", "dll", "ico", "icl", "cpl", "scr", "mun"]
                .iter()
                .any(|x| e.eq_ignore_ascii_case(x))
        });
        if has_icons && let Some(bitmap) = private_extract(path, index, px) {
            return Some(bitmap);
        }
        shell_icon(path, px)
    }
}

fn private_extract(path: &Path, index: i32, px: u32) -> Option<IconBitmap> {
    let wide = to_wide(path.as_os_str());
    if wide.len() > 260 {
        return None; // PrivateExtractIconsW only accepts MAX_PATH-sized buffers.
    }
    let mut name = [0u16; 260];
    name[..wide.len()].copy_from_slice(&wide);
    let mut icons = [HICON::default(); 1];
    let size = px as i32;
    // LR_DEFAULTCOLOR (0) keeps the full 32-bit colour depth.
    let count =
        unsafe { PrivateExtractIconsW(&name, index, size, size, Some(&mut icons), None, 0) };
    if count == 0 || count == u32::MAX || icons[0].is_invalid() {
        return None;
    }
    hicon_to_bitmap(icons[0])
}

fn shell_icon(path: &Path, px: u32) -> Option<IconBitmap> {
    if !path.exists() {
        return None;
    }
    let wide = to_wide(path.as_os_str());
    let mut info = SHFILEINFOW::default();
    let result = unsafe {
        SHGetFileInfoW(
            PCWSTR(wide.as_ptr()),
            FILE_FLAGS_AND_ATTRIBUTES(0),
            Some(&mut info),
            size_of::<SHFILEINFOW>() as u32,
            SHGFI_SYSICONINDEX,
        )
    };
    if result == 0 {
        return None;
    }
    // SHIL_EXTRALARGE = 2 (48 px), SHIL_JUMBO = 4 (256 px).
    let class = if px <= 48 { 2 } else { 4 };
    let list: IImageList = unsafe { SHGetImageList(class) }.ok()?;
    let icon = unsafe { list.GetIcon(info.iIcon, ILD_TRANSPARENT.0) }.ok()?;
    hicon_to_bitmap(icon)
}

/// Converts and **destroys** `icon`.
fn hicon_to_bitmap(icon: HICON) -> Option<IconBitmap> {
    let mut info = ICONINFO::default();
    unsafe { GetIconInfo(icon, &mut info) }.ok()?;
    let result = (|| {
        if info.hbmColor.is_invalid() {
            return None; // Monochrome icons are not worth supporting.
        }
        let mut bmp = BITMAP::default();
        let got = unsafe {
            GetObjectW(
                info.hbmColor.into(),
                size_of::<BITMAP>() as i32,
                Some(&mut bmp as *mut BITMAP as *mut c_void),
            )
        };
        if got == 0 || bmp.bmWidth <= 0 || bmp.bmHeight <= 0 {
            return None;
        }
        let (w, h) = (bmp.bmWidth as usize, bmp.bmHeight as usize);
        let hdc = unsafe { GetDC(None) };
        let read = |bitmap, buf: &mut Vec<u8>| -> bool {
            let mut bi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w as i32,
                    biHeight: -(h as i32), // top-down
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let lines = unsafe {
                GetDIBits(
                    hdc,
                    bitmap,
                    0,
                    h as u32,
                    Some(buf.as_mut_ptr() as *mut c_void),
                    &mut bi,
                    DIB_RGB_COLORS,
                )
            };
            lines != 0
        };
        let mut bgra = vec![0u8; w * h * 4];
        let ok = read(info.hbmColor, &mut bgra);
        // Old-style icons carry no alpha in the colour bitmap: use the AND mask instead.
        if ok && bgra.chunks_exact(4).all(|p| p[3] == 0) && !info.hbmMask.is_invalid() {
            let mut mask = vec![0u8; w * h * 4];
            if read(info.hbmMask, &mut mask) {
                for (px, m) in bgra.chunks_exact_mut(4).zip(mask.chunks_exact(4)) {
                    px[3] = if m[0] == 0 { 255 } else { 0 };
                }
            }
        }
        unsafe { ReleaseDC(None, hdc) };
        ok.then_some(IconBitmap {
            width: w as u32,
            height: h as u32,
            bgra,
        })
    })();
    unsafe {
        if !info.hbmColor.is_invalid() {
            let _ = DeleteObject(HGDIOBJ(info.hbmColor.0));
        }
        if !info.hbmMask.is_invalid() {
            let _ = DeleteObject(HGDIOBJ(info.hbmMask.0));
        }
        let _ = DestroyIcon(icon);
    }
    result
}
