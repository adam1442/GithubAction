//! `<data>/logs/app.log`: Rust panics and frontend errors (size-capped, plain text, no telemetry).
use std::fs;
use std::io::{self, Write};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

pub const MAX_BYTES: u64 = 256 * 1024;
const MAX_LINE: usize = 4000;

/// One log line: control characters become spaces, the length is capped.
pub fn sanitize_line(text: &str) -> String {
    text.chars().map(|c| if c.is_control() { ' ' } else { c }).take(MAX_LINE).collect()
}

/// Keeps the newest half of the file (cut at a line boundary) once it grows past `MAX_BYTES`.
fn trim(path: &Path) -> io::Result<()> {
    let len = fs::metadata(path)?.len();
    if len <= MAX_BYTES {
        return Ok(());
    }
    let bytes = fs::read(path)?;
    let mut from = bytes.len() / 2;
    while from < bytes.len() && bytes[from] != b'\n' {
        from += 1;
    }
    let keep = if from < bytes.len() { &bytes[from + 1..] } else { &bytes[..0] };
    fs::write(path, keep)
}

pub fn append(data: &Path, source: &str, message: &str) -> io::Result<()> {
    let dir = data.join("logs");
    fs::create_dir_all(&dir)?;
    let path = dir.join("app.log");
    let secs = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let mut file = fs::OpenOptions::new().create(true).append(true).open(&path)?;
    writeln!(file, "[{secs}] {}: {}", sanitize_line(source), sanitize_line(message))?;
    drop(file);
    trim(&path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_are_sanitised_and_the_file_stays_capped() {
        assert_eq!(sanitize_line("a\nb\u{1b}[31m"), "a b [31m");
        assert_eq!(sanitize_line(&"x".repeat(10_000)).len(), MAX_LINE);
        let dir = std::env::temp_dir().join(format!("kekenik-applog-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let msg = "m".repeat(1000);
        for _ in 0..600 {
            append(&dir, "test", &msg).unwrap();
        }
        let size = fs::metadata(dir.join("logs").join("app.log")).unwrap().len();
        assert!(size <= MAX_BYTES + 2048, "size {size}");
        let _ = fs::remove_dir_all(&dir);
    }
}
