//! Diagnostics log of every shell start: `<data>/logs/spawn.log`, capped at 1 MB (one rotated copy `spawn.log.1`).
//! Contains profile ids, executable paths, arguments and environment variable *names* — never values and never typed input.
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub const MAX_LOG_BYTES: u64 = 1024 * 1024;

pub fn logs_dir(data: &Path) -> PathBuf {
    data.join("logs")
}

#[derive(Debug, Clone)]
pub struct SpawnLog {
    path: PathBuf,
    tag: String,
}

impl SpawnLog {
    /// `None` when the log folder cannot be created (diagnostics must never break a spawn).
    pub fn new(data: &Path, tag: &str) -> Option<SpawnLog> {
        let dir = logs_dir(data);
        fs::create_dir_all(&dir).ok()?;
        Some(SpawnLog { path: dir.join("spawn.log"), tag: tag.to_string() })
    }

    pub fn line(&self, msg: &str) {
        self.append(&format!("{} [{}] {}\n", timestamp(), self.tag, msg));
    }

    /// Header line followed by the body, indented so it cannot be mistaken for log lines.
    pub fn block(&self, header: &str, body: &str) {
        let mut text = format!("{} [{}] {}\n", timestamp(), self.tag, header);
        for l in body.lines() {
            text.push_str("    | ");
            text.push_str(l);
            text.push('\n');
        }
        self.append(&text);
    }

    fn append(&self, text: &str) {
        self.rotate_if_needed();
        if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(&self.path) {
            let _ = f.write_all(text.as_bytes());
        }
    }

    fn rotate_if_needed(&self) {
        let too_big = fs::metadata(&self.path).map(|m| m.len() >= MAX_LOG_BYTES).unwrap_or(false);
        if too_big {
            let old = self.path.with_extension("log.1");
            let _ = fs::remove_file(&old);
            let _ = fs::rename(&self.path, &old);
        }
    }
}

/// Last `max` bytes of terminal output as readable text: ESC shown as `\e`, other control characters dropped, CR removed.
pub fn printable_tail(bytes: &[u8], max: usize) -> String {
    let start = bytes.len().saturating_sub(max);
    let text = String::from_utf8_lossy(&bytes[start..]);
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\u{1b}' => out.push_str("\\e"),
            '\n' | '\t' => out.push(c),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out
}

fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = (if mp < 10 { mp + 3 } else { mp - 9 }) as u32;
    let year = yoe + era * 400 + if month <= 2 { 1 } else { 0 };
    (year, month, day)
}

/// `YYYY-MM-DD HH:MM:SS.mmm` in UTC.
fn timestamp() -> String {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    let secs = now.as_secs() as i64;
    let (y, m, d) = civil_from_days(secs.div_euclid(86_400));
    let rem = secs.rem_euclid(86_400);
    format!("{y:04}-{m:02}-{d:02} {:02}:{:02}:{:02}.{:03}Z", rem / 3600, (rem % 3600) / 60, rem % 60, now.subsec_millis())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn civil_dates() {
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(civil_from_days(19_723), (2024, 1, 1));
        assert_eq!(civil_from_days(19_782), (2024, 2, 29));
    }

    #[test]
    fn tail_is_readable() {
        let raw = b"\x1b[31mFailed to create instance\x1b[0m\r\nline2";
        let t = printable_tail(raw, 2048);
        assert!(t.contains("\\e[31mFailed to create instance\\e[0m\nline2"));
        assert_eq!(printable_tail(b"abcdef", 3), "def");
    }

    #[test]
    fn log_rotates_at_one_megabyte() {
        let dir = std::env::temp_dir().join(format!("kekenik-spawnlog-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let log = SpawnLog::new(&dir, "pwsh#1").unwrap();
        log.line("hello");
        let big = "x".repeat(MAX_LOG_BYTES as usize);
        fs::write(dir.join("logs").join("spawn.log"), big).unwrap();
        log.line("after rotation");
        assert!(dir.join("logs").join("spawn.log.1").is_file());
        let current = fs::read_to_string(dir.join("logs").join("spawn.log")).unwrap();
        assert!(current.contains("[pwsh#1] after rotation") && current.len() < 200);
        let _ = fs::remove_dir_all(&dir);
    }
}
