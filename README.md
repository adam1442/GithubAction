# GlassDock

A lightweight, macOS-inspired **floating application dock for Windows 10**, written in **Rust** with
the **[GPUI](https://gpui.rs)** GUI framework. Version **0.2.0**. The application and its settings
are in English.

> **Honest status.** The platform-independent core (configuration, profiles, search, folder
> listing, launching logic, layout/animation/magnification maths) is compiled and unit-tested
> (`cargo test`: 222 passing). The Windows-only shell (GPUI views, tray, Win32 calls) **could not
> be type-checked or run in the environment that produced this release** (Linux sandbox with 2 GB
> RAM; `rustc` is killed while checking the `windows` crate). **No Windows binary is provided and
> no Windows runtime test has been performed.** Your first step on a Windows 10 machine is
> `cargo build --release` and fixing any compile errors in `src/app.rs`, `src/ui/*` and
> `src/platform/windows/*` - see [HANDOFF.md](HANDOFF.md).

## Features

| Area | What you get |
|---|---|
| Dock | Horizontal or vertical; top / bottom / left / right / floating; drag to move and snap; multi-monitor with disconnect fallback; auto-hide; always-on-top; lock |
| Applications | Add by drag & drop or file picker (`.exe`, `.lnk`, `.url`, documents, folders); reorder, rename, custom icon, remove; invalid-path detection; run as administrator; open file location |
| Liquid Glass | Five presets; opacity, simulated frost (blur), reflection, shadow, corner radius, tint; live preview |
| Magnification | macOS-style icon magnification (both orientations), tooltips |
| Animation engine | Hover, click, launch, show/hide; speed, easing, intensity; **no frames are rendered while idle** |
| **Profiles** | Unlimited-ish (12) named profiles, each with its own applications, layout, appearance, animation and performance settings; create (from Development / Gaming / Productivity / Design templates or empty), rename, duplicate, delete, switch (settings window or tray) |
| **Folder stacks** | Add a folder to the dock; clicking it opens a compact popup (grid or list) with files and sub-folders; open files, navigate into folders, "Open in Explorer"; closes on outside click or Esc; listings are cached and bounded |
| **Quick Search** | Global shortcut (default `Ctrl+Alt+Space`, 4 presets) opens a search box over dock items, recent applications and Start-menu shortcuts; Up/Down, Enter, Esc |
| **Recent applications** | Opt-in; limit 1-12; clear history; shown in Quick Search and the tray menu |
| **Quick actions** | Tray menu: Show/Hide Dock, Lock/Unlock, Quick Search, Profile switch, Recent applications, Settings, Exit; configurable tray double-click |
| Startup & tray | Start with Windows (per-user `Run` key, no admin), start minimized, tray-only mode, graceful exit |
| Performance | Performance / Balanced / Quality modes, blur quality, animation quality, minimal background activity |
| Storage | Installed (`%APPDATA%`) or portable (`portable.flag`); atomic writes with one-generation backup; versioned migration (v1 -> v4) |

## Requirements

* Windows 10 version 1809 or newer, x86_64, a Direct3D 11 capable GPU/driver.
* To build: Rust stable (see `rust-toolchain.toml`), the MSVC build tools and the Windows 10/11 SDK
  (`rc.exe` is needed for the embedded manifest). No administrator rights are needed to *run*.

## Build

```powershell
cargo fmt --check
cargo test                      # core tests (also run on Linux/macOS)
cargo build --release           # -> target\release\glassdock.exe
```

Without the Windows SDK: `cargo build --release --no-default-features` (skips the manifest; DPI
awareness then depends on GPUI defaults). Packaging: [docs/RELEASING.md](docs/RELEASING.md).

### Build a portable Windows ZIP with GitHub Actions

Push this project to a GitHub repository, then open **Actions → Build portable Windows x64 → Run
workflow**. The manual workflow builds only the optimized `x86_64-pc-windows-msvc` executable and
packages it; it does **not** rerun tests, formatting, or clippy. Download the ZIP and SHA-256 file
from the completed workflow's **Artifacts** section (artifact retention: 30 days). The ZIP contains
`glassdock.exe`, `portable.flag`, `README.md`, `LICENSE`, and `RELEASE_NOTES.md`.

The workflow compiles the Windows-only code for the first time in a Windows environment. A
successful workflow build is not a substitute for the Windows runtime checklist in `HANDOFF.md`.

## Portable and installed mode

* **Portable**: create an empty file `portable.flag` next to `glassdock.exe`. All data lives in
  `GlassDockData\` beside the exe. If that folder is not writable (for example `C:\Program Files`)
  GlassDock falls back to installed mode and tells you why in a tray notification.
* **Installed**: no marker; settings in `%APPDATA%\GlassDock\settings.json`, logs and the icon
  cache in `%LOCALAPPDATA%\GlassDock\`. The optional Inno Setup script in `installer/` installs per
  user (no admin) and runs `glassdock.exe --remove-startup` on uninstall.

## Configuration storage

| File | Purpose |
|---|---|
| `settings.json` | Everything, schema v4. Written atomically (temp file, `fsync`, rename). |
| `settings.json.bak` | The previous good save; used automatically if `settings.json` is ever corrupt. |
| `settings.json.corrupt-<time>` | A damaged file moved aside (never deleted). |
| `appearance.json` | Mirror of the appearance section (settings.json is authoritative). |
| `logs/`, `icons/` cache | Rotating log; pruned icon cache. |

An annotated example is in `config-examples/settings.example.json`.

## Keyboard shortcuts

| Shortcut | Action |
|---|---|
| `Ctrl+Alt+Space` (configurable) | Open / close Quick Search (global) |
| Up / Down / Tab | Move through search results |
| Enter | Launch the selected result |
| Esc | Close Quick Search or a folder popup |
| Backspace (folder popup) | Go up one folder |
| Enter / Esc (rename fields) | Save / cancel |

Command line: `--settings`, `--remove-startup`, `--help`, `--version`.

## Known limitations

* No Windows build or runtime verification yet (see the status box above).
* "Blur" is simulated frost layers; GPUI exposes no live backdrop blur (see `docs/rendering.md`).
* Folder popups show coloured file-type tiles, not per-file shell icons (keeps big folders cheap).
* Quick Search covers dock items, recents and Start-menu `.lnk`/`.url` files (scanned once on the
  first use, bounded to 1500 entries); it is not a file-system indexer and does not list UWP apps.
* The search shortcut is chosen from four presets; there is no free-form key recorder.
* The folder popup reads a folder on the UI thread (bounded to 5000 entries); a very slow network
  share can make the first click feel slow.
* The settings window is a single scrolling page (sections: General, Dock, Behavior, Appearance,
  Icons, Animations, Performance, Launcher, Profiles, Applications, About), dark only.
* English only.

## Documentation

[HANDOFF.md](HANDOFF.md) (architecture and verification), [CHANGELOG.md](CHANGELOG.md),
[RELEASE_NOTES.md](RELEASE_NOTES.md), [docs/PERFORMANCE.md](docs/PERFORMANCE.md),
[docs/RELEASING.md](docs/RELEASING.md), [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md),
[docs/rendering.md](docs/rendering.md).

License: MIT.
