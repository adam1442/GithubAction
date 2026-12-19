//! Git via the CLI (docs/BACKEND_CONTRACT.md → Stage 05). Every call: `--no-optional-locks`, no console window, 10 s timeout.
use crate::winproc::no_window;
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::thread;
use std::time::Duration;
use wait_timeout::ChildExt;

pub const TIMEOUT: Duration = Duration::from_secs(10);
pub const NOT_REPO: &str = "Not a git repository";
const MISSING: &str = "Git executable not found — set its path in Settings → Git";

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GitFileChange {
    pub path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub orig_path: Option<String>,
    pub index: String,
    pub worktree: String,
    pub kind: String,
}

#[derive(Debug, Clone, Default, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GitStatus {
    pub root: String,
    pub branch: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub upstream: Option<String>,
    pub ahead: u32,
    pub behind: u32,
    pub detached: bool,
    pub staged: Vec<GitFileChange>,
    pub unstaged: Vec<GitFileChange>,
    pub untracked: Vec<GitFileChange>,
    pub conflicted: Vec<GitFileChange>,
    pub stash_count: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub operation: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub head: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub truncated: Option<u32>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GitBranchInfo {
    pub name: String,
    pub current: bool,
    pub remote: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub upstream: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ahead: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub behind: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subject: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GitLogEntry {
    pub hash: String,
    pub short: String,
    pub parents: Vec<String>,
    pub refs: Vec<String>,
    pub author: String,
    pub email: String,
    pub date: String,
    pub subject: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StatusOptions {
    pub untracked: Option<String>,
    pub limit: Option<usize>,
    pub ignore_submodules: Option<bool>,
}

// ───────────────────────────── parsing (pure) ─────────────────────────────

fn letter(c: char) -> char {
    if c == '.' {
        ' '
    } else {
        c
    }
}

fn kind_of(c: char) -> &'static str {
    match c {
        'A' => "added",
        'D' => "deleted",
        'R' | 'C' => "renamed",
        'T' => "typechange",
        _ => "modified",
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct ParsedStatus {
    pub branch: Option<String>,
    pub oid: Option<String>,
    pub detached: bool,
    pub upstream: Option<String>,
    pub ahead: u32,
    pub behind: u32,
    pub staged: Vec<GitFileChange>,
    pub unstaged: Vec<GitFileChange>,
    pub untracked: Vec<GitFileChange>,
    pub conflicted: Vec<GitFileChange>,
    pub truncated: u32,
}

/// Parses `git status --porcelain=v2 -b -z` (NUL separated records, paths unquoted).
pub fn parse_status_v2(text: &str, limit: Option<usize>) -> ParsedStatus {
    let mut out = ParsedStatus::default();
    let mut records = text.split('\0').filter(|r| !r.is_empty());
    let mut count = 0usize;
    while let Some(rec) = records.next() {
        if let Some(header) = rec.strip_prefix("# ") {
            if let Some(v) = header.strip_prefix("branch.oid ") {
                out.oid = Some(v.to_string());
            } else if let Some(v) = header.strip_prefix("branch.head ") {
                if v == "(detached)" {
                    out.detached = true;
                } else {
                    out.branch = Some(v.to_string());
                }
            } else if let Some(v) = header.strip_prefix("branch.upstream ") {
                out.upstream = Some(v.to_string());
            } else if let Some(v) = header.strip_prefix("branch.ab ") {
                for part in v.split_whitespace() {
                    if let Some(n) = part.strip_prefix('+') {
                        out.ahead = n.parse().unwrap_or(0);
                    } else if let Some(n) = part.strip_prefix('-') {
                        out.behind = n.parse().unwrap_or(0);
                    }
                }
            }
            continue;
        }
        let tag = rec.as_bytes()[0];
        if tag == b'!' {
            continue;
        }
        // field layout per git-status(1): 1 = 9 fields, 2 = 10 (+ original path record), u = 11, ? = path
        let (xy, path, orig): (String, String, Option<String>) = match tag {
            b'1' => {
                let p: Vec<&str> = rec.splitn(9, ' ').collect();
                if p.len() < 9 {
                    continue;
                }
                (p[1].to_string(), p[8].to_string(), None)
            }
            b'2' => {
                let p: Vec<&str> = rec.splitn(10, ' ').collect();
                let orig = records.next().map(|s| s.to_string());
                if p.len() < 10 {
                    continue;
                }
                (p[1].to_string(), p[9].to_string(), orig)
            }
            b'u' => {
                let p: Vec<&str> = rec.splitn(11, ' ').collect();
                if p.len() < 11 {
                    continue;
                }
                (p[1].to_string(), p[10].to_string(), None)
            }
            b'?' => ("??".to_string(), rec.get(2..).unwrap_or("").to_string(), None),
            _ => continue,
        };
        if let Some(l) = limit {
            if count >= l {
                out.truncated += 1;
                continue;
            }
        }
        count += 1;
        let mut chars = xy.chars();
        let x = letter(chars.next().unwrap_or('.'));
        let y = letter(chars.next().unwrap_or('.'));
        let make = |index: char, worktree: char, kind: &str| GitFileChange {
            path: path.clone(),
            orig_path: orig.clone(),
            index: index.to_string(),
            worktree: worktree.to_string(),
            kind: kind.to_string(),
        };
        match tag {
            b'u' => out.conflicted.push(make(x, y, "conflicted")),
            b'?' => out.untracked.push(make('?', '?', "untracked")),
            _ => {
                if x != ' ' {
                    out.staged.push(make(x, y, kind_of(x)));
                }
                if y != ' ' {
                    out.unstaged.push(make(x, y, kind_of(y)));
                }
            }
        }
    }
    out
}

fn parse_track(track: &str) -> (u32, u32) {
    let (mut ahead, mut behind) = (0, 0);
    for part in track.split(',') {
        let part = part.trim();
        if let Some(n) = part.strip_prefix("ahead ") {
            ahead = n.trim().parse().unwrap_or(0);
        } else if let Some(n) = part.strip_prefix("behind ") {
            behind = n.trim().parse().unwrap_or(0);
        }
    }
    (ahead, behind)
}

/// Format: `%(HEAD)%00%(refname)%00%(refname:short)%00%(upstream:short)%00%(upstream:track,nobracket)%00%(contents:subject)` per line.
pub fn parse_branches(text: &str) -> Vec<GitBranchInfo> {
    let mut out = Vec::new();
    for line in text.lines() {
        let f: Vec<&str> = line.split('\0').collect();
        if f.len() < 6 || f[1].is_empty() || f[1].ends_with("/HEAD") {
            continue;
        }
        let upstream = (!f[3].is_empty()).then(|| f[3].to_string());
        let (ahead, behind) = if upstream.is_some() { let t = parse_track(f[4]); (Some(t.0), Some(t.1)) } else { (None, None) };
        out.push(GitBranchInfo {
            name: f[2].to_string(),
            current: f[0].trim() == "*",
            remote: f[1].starts_with("refs/remotes/"),
            upstream,
            ahead,
            behind,
            subject: (!f[5].is_empty()).then(|| f[5].to_string()),
        });
    }
    out
}

/// Format: `%H%x1f%P%x1f%D%x1f%an%x1f%ae%x1f%aI%x1f%s%x1e`.
pub fn parse_log(text: &str) -> Vec<GitLogEntry> {
    text.split('\x1e')
        .filter_map(|rec| {
            let rec = rec.trim_start_matches(['\n', '\r']);
            if rec.trim().is_empty() {
                return None;
            }
            let f: Vec<&str> = rec.splitn(7, '\x1f').collect();
            if f.len() < 7 {
                return None;
            }
            Some(GitLogEntry {
                hash: f[0].to_string(),
                short: f[0].chars().take(7).collect(),
                parents: f[1].split_whitespace().map(|s| s.to_string()).collect(),
                refs: f[2].split(", ").filter(|s| !s.is_empty()).map(|s| s.to_string()).collect(),
                author: f[3].to_string(),
                email: f[4].to_string(),
                date: f[5].to_string(),
                subject: f[6].trim_end().to_string(),
            })
        })
        .collect()
}

/// Git prints `C:/x/y` on Windows; the UI uses native separators.
pub fn native_path(p: &str) -> String {
    let b = p.as_bytes();
    if b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b[2] == b'/' || b[2] == b'\\') {
        p.replace('/', "\\")
    } else {
        p.to_string()
    }
}

// ───────────────────────────── process runner ─────────────────────────────

pub struct Output {
    pub stdout: String,
    pub stderr: String,
    pub code: i32,
}

fn first_line(s: &str) -> Option<&str> {
    s.lines().map(|l| l.trim()).find(|l| !l.is_empty())
}

/// Error text for a failed call: first stderr line (git prints some failures on stdout, e.g. `nothing to commit`).
pub fn failure_message(o: &Output) -> String {
    let combined = format!("{}\n{}", o.stderr, o.stdout).to_lowercase();
    if combined.contains("not a git repository") {
        return NOT_REPO.to_string();
    }
    if combined.contains("nothing to commit") || combined.contains("no changes added to commit") || combined.contains("nothing added to commit") {
        return "nothing to commit".to_string();
    }
    first_line(&o.stderr).or_else(|| first_line(&o.stdout)).unwrap_or("git failed").to_string()
}

pub struct GitRunner {
    exe: String,
}

impl GitRunner {
    /// `exe` empty = `git` from PATH.
    pub fn new(exe: &str) -> Self {
        let exe = exe.trim();
        GitRunner { exe: if exe.is_empty() { "git".to_string() } else { exe.to_string() } }
    }

    pub fn run(&self, cwd: &str, args: &[&str], stdin: Option<&str>) -> Result<Output, String> {
        if !Path::new(cwd).is_dir() {
            return Err(NOT_REPO.to_string());
        }
        let mut cmd = Command::new(&self.exe);
        cmd.args(["--no-optional-locks", "-c", "core.quotepath=false", "-c", "color.ui=never", "-c", "i18n.logOutputEncoding=UTF-8"])
            .args(args)
            .current_dir(cwd)
            .env("GIT_OPTIONAL_LOCKS", "0")
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GCM_INTERACTIVE", "never")
            .env("LC_ALL", "C")
            .stdin(if stdin.is_some() { Stdio::piped() } else { Stdio::null() })
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        no_window(&mut cmd);
        let mut child = cmd.spawn().map_err(|e| if e.kind() == std::io::ErrorKind::NotFound { MISSING.to_string() } else { format!("Could not start git: {e}") })?;
        let mut out = child.stdout.take().ok_or("git: no stdout")?;
        let mut err = child.stderr.take().ok_or("git: no stderr")?;
        let h_out = thread::spawn(move || {
            let mut b = Vec::new();
            let _ = out.read_to_end(&mut b);
            b
        });
        let h_err = thread::spawn(move || {
            let mut b = Vec::new();
            let _ = err.read_to_end(&mut b);
            b
        });
        if let (Some(input), Some(mut si)) = (stdin, child.stdin.take()) {
            let _ = si.write_all(input.as_bytes());
        }
        match child.wait_timeout(TIMEOUT) {
            Ok(Some(status)) => Ok(Output {
                stdout: String::from_utf8_lossy(&h_out.join().unwrap_or_default()).into_owned(),
                stderr: String::from_utf8_lossy(&h_err.join().unwrap_or_default()).into_owned(),
                code: status.code().unwrap_or(-1),
            }),
            Ok(None) => {
                // the reader threads end by themselves once the pipes close; they are intentionally not joined
                let _ = child.kill();
                let _ = child.wait();
                Err("git timed out after 10 s".to_string())
            }
            Err(e) => Err(format!("git failed: {e}")),
        }
    }

    fn ok(&self, cwd: &str, args: &[&str], stdin: Option<&str>) -> Result<Output, String> {
        let o = self.run(cwd, args, stdin)?;
        if o.code != 0 {
            return Err(failure_message(&o));
        }
        Ok(o)
    }

    fn exists(&self, cwd: &str, refname: &str) -> bool {
        self.run(cwd, &["rev-parse", "--verify", "--quiet", refname], None).map(|o| o.code == 0).unwrap_or(false)
    }

    fn has_commits(&self, cwd: &str) -> bool {
        self.exists(cwd, "HEAD")
    }

    pub fn status(&self, cwd: &str, opts: &StatusOptions) -> Result<Option<GitStatus>, String> {
        let top = match self.run(cwd, &["rev-parse", "--show-toplevel"], None) {
            Ok(o) => o,
            Err(e) if e == NOT_REPO => return Ok(None),
            Err(e) => return Err(e),
        };
        if top.code != 0 {
            let msg = failure_message(&top);
            return if msg == NOT_REPO || top.code == 128 { Ok(None) } else { Err(msg) };
        }
        let root = native_path(top.stdout.trim());
        let untracked = match opts.untracked.as_deref() {
            Some("all") => "--untracked-files=all",
            Some("no") => "--untracked-files=no",
            _ => "--untracked-files=normal",
        };
        let mut args = vec!["status", "--porcelain=v2", "-b", "-z", untracked];
        if opts.ignore_submodules.unwrap_or(false) {
            args.push("--ignore-submodules=all");
        }
        let status = self.ok(cwd, &args, None)?;
        let parsed = parse_status_v2(&status.stdout, opts.limit);

        // stash count + in-progress operation, resolved relative to cwd by git itself (worktrees / submodules safe)
        let mut stash_count = 0u32;
        let mut operation: Option<String> = None;
        let paths = self.run(
            cwd,
            &["rev-parse", "--git-path", "logs/refs/stash", "--git-path", "MERGE_HEAD", "--git-path", "rebase-merge", "--git-path", "rebase-apply", "--git-path", "CHERRY_PICK_HEAD", "--git-path", "BISECT_LOG"],
            None,
        );
        if let Ok(p) = paths {
            if p.code == 0 {
                let lines: Vec<&str> = p.stdout.lines().collect();
                let abs = |rel: &str| {
                    let path = Path::new(rel);
                    if path.is_absolute() { path.to_path_buf() } else { Path::new(cwd).join(path) }
                };
                if lines.len() >= 6 {
                    if let Ok(text) = std::fs::read_to_string(abs(lines[0])) {
                        stash_count = text.lines().count() as u32;
                    }
                    operation = if abs(lines[1]).exists() {
                        Some("merge")
                    } else if abs(lines[2]).exists() || abs(lines[3]).exists() {
                        Some("rebase")
                    } else if abs(lines[4]).exists() {
                        Some("cherry-pick")
                    } else if abs(lines[5]).exists() {
                        Some("bisect")
                    } else {
                        None
                    }
                    .map(|s| s.to_string());
                }
            }
        }

        let head = if parsed.detached { parsed.oid.as_deref().filter(|o| *o != "(initial)").map(|o| o.chars().take(7).collect()) } else { None };
        Ok(Some(GitStatus {
            root,
            branch: parsed.branch,
            upstream: parsed.upstream,
            ahead: parsed.ahead,
            behind: parsed.behind,
            detached: parsed.detached,
            staged: parsed.staged,
            unstaged: parsed.unstaged,
            untracked: parsed.untracked,
            conflicted: parsed.conflicted,
            stash_count,
            operation,
            head,
            truncated: (parsed.truncated > 0).then_some(parsed.truncated),
        }))
    }

    pub fn branches(&self, cwd: &str) -> Result<Vec<GitBranchInfo>, String> {
        let o = self.ok(
            cwd,
            &["branch", "--all", "--format=%(HEAD)%00%(refname)%00%(refname:short)%00%(upstream:short)%00%(upstream:track,nobracket)%00%(contents:subject)"],
            None,
        )?;
        Ok(parse_branches(&o.stdout))
    }

    pub fn log(&self, cwd: &str, limit: u32, all: bool) -> Result<Vec<GitLogEntry>, String> {
        let n = limit.clamp(1, 5000).to_string();
        let mut args = vec!["log", "--format=%H%x1f%P%x1f%D%x1f%an%x1f%ae%x1f%aI%x1f%s%x1e", "--date-order", "-n", n.as_str()];
        if all {
            args.extend(["--exclude=refs/stash", "--all"]);
        }
        let o = self.run(cwd, &args, None)?;
        if o.code != 0 {
            if o.stderr.contains("does not have any commits") {
                return Ok(Vec::new());
            }
            return Err(failure_message(&o));
        }
        Ok(parse_log(&o.stdout))
    }

    pub fn diff(&self, cwd: &str, path: Option<&str>, staged: bool, context: Option<u32>) -> Result<String, String> {
        let u = context.map(|c| format!("-U{}", c.min(1000)));
        if let Some(p) = path {
            let untracked = !staged && self.run(cwd, &["ls-files", "--others", "--exclude-standard", "--", p], None).map(|o| o.code == 0 && !o.stdout.trim().is_empty()).unwrap_or(false);
            if untracked {
                let mut args = vec!["diff", "--no-color", "--no-ext-diff", "--no-index"];
                if let Some(u) = &u {
                    args.push(u);
                }
                args.extend(["--", "/dev/null", p]);
                let o = self.run(cwd, &args, None)?;
                if o.code > 1 {
                    return Err(failure_message(&o));
                }
                return Ok(o.stdout);
            }
        }
        let mut args = vec!["diff", "--no-color", "--no-ext-diff"];
        if staged {
            args.push("--cached");
        }
        if let Some(u) = &u {
            args.push(u);
        }
        if let Some(p) = path {
            args.extend(["--", p]);
        }
        Ok(self.ok(cwd, &args, None)?.stdout)
    }

    pub fn show(&self, cwd: &str, hash: &str) -> Result<String, String> {
        if hash.starts_with('-') || hash.trim().is_empty() {
            return Err("Invalid commit".to_string());
        }
        Ok(self.ok(cwd, &["show", "--format=", "--no-color", "--no-ext-diff", "--patch", hash], None)?.stdout)
    }

    pub fn stage(&self, cwd: &str, paths: &[String]) -> Result<(), String> {
        if paths.is_empty() {
            return Ok(());
        }
        let mut args: Vec<&str> = vec!["add", "-A", "--"];
        args.extend(paths.iter().map(|s| s.as_str()));
        self.ok(cwd, &args, None).map(|_| ())
    }

    pub fn unstage(&self, cwd: &str, paths: &[String]) -> Result<(), String> {
        if paths.is_empty() {
            return Ok(());
        }
        let mut args: Vec<&str> = if self.has_commits(cwd) { vec!["restore", "--staged", "--"] } else { vec!["rm", "--cached", "-r", "--"] };
        args.extend(paths.iter().map(|s| s.as_str()));
        self.ok(cwd, &args, None).map(|_| ())
    }

    pub fn commit(&self, cwd: &str, message: &str, amend: bool) -> Result<(), String> {
        let mut args = vec!["commit"];
        if amend {
            args.push("--amend");
        }
        args.extend(["-F", "-"]);
        self.ok(cwd, &args, Some(message)).map(|_| ())
    }

    pub fn checkout(&self, cwd: &str, refname: &str, create: bool) -> Result<(), String> {
        let r = refname.trim();
        if r.is_empty() || r.starts_with('-') {
            return Err("Invalid ref".to_string());
        }
        let args: Vec<&str> = if create {
            vec!["checkout", "-b", r]
        } else if self.exists(cwd, &format!("refs/heads/{r}")) {
            vec!["checkout", r]
        } else if self.exists(cwd, &format!("refs/remotes/{r}")) {
            vec!["checkout", "--track", r]
        } else if self.exists(cwd, &format!("refs/tags/{r}")) || self.exists(cwd, &format!("{r}^{{commit}}")) {
            vec!["checkout", "--detach", r]
        } else {
            vec!["checkout", r]
        };
        self.ok(cwd, &args, None).map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_porcelain_v2() {
        let text = "# branch.oid abcdef1234567890\0# branch.head main\0# branch.upstream origin/main\0# branch.ab +2 -1\0\
1 .M N... 100644 100644 100644 aaa bbb src/lib.rs\0\
1 A. N... 000000 100644 100644 000 ccc new file.txt\0\
1 MM N... 100644 100644 100644 aaa ddd both.rs\0\
2 R. N... 100644 100644 100644 aaa eee R100 renamed.rs\0old.rs\0\
u UU N... 100644 100644 100644 100644 a b c conflict.rs\0\
? dir/файл.txt\0\
! ignored.log\0";
        let p = parse_status_v2(text, None);
        assert_eq!(p.branch.as_deref(), Some("main"));
        assert_eq!((p.ahead, p.behind), (2, 1));
        assert_eq!(p.upstream.as_deref(), Some("origin/main"));
        assert_eq!(p.staged.iter().map(|c| c.path.as_str()).collect::<Vec<_>>(), ["new file.txt", "both.rs", "renamed.rs"]);
        assert_eq!(p.unstaged.iter().map(|c| c.path.as_str()).collect::<Vec<_>>(), ["src/lib.rs", "both.rs"]);
        assert_eq!(p.staged[2].orig_path.as_deref(), Some("old.rs"));
        assert_eq!(p.staged[2].kind, "renamed");
        assert_eq!(p.unstaged[0].index, " ");
        assert_eq!(p.unstaged[0].worktree, "M");
        assert_eq!(p.conflicted[0].path, "conflict.rs");
        assert_eq!(p.untracked[0].path, "dir/файл.txt");
        assert_eq!(p.untracked[0].index, "?");
    }

    #[test]
    fn limit_counts_truncated_and_keeps_rename_records_in_sync() {
        let text = "# branch.head x\0? a\0? b\02 R. N... 1 1 1 a b R100 new\0old\0? c\0";
        let p = parse_status_v2(text, Some(2));
        assert_eq!(p.untracked.len(), 2);
        assert_eq!(p.truncated, 2);
    }

    #[test]
    fn detached_head() {
        let p = parse_status_v2("# branch.oid 0123456789abcdef\0# branch.head (detached)\0", None);
        assert!(p.detached && p.branch.is_none());
    }

    #[test]
    fn parses_branches_and_log() {
        let text = "*\0refs/heads/main\0main\0origin/main\0ahead 2, behind 1\0Fix things\n \0refs/remotes/origin/HEAD\0origin/HEAD\0\0\0\n \0refs/remotes/origin/dev\0origin/dev\0\0\0Dev work\n*\0\0(HEAD detached at abc)\0\0\0\n";
        let b = parse_branches(text);
        assert_eq!(b.len(), 2);
        assert!(b[0].current && !b[0].remote && b[0].ahead == Some(2) && b[0].behind == Some(1));
        assert!(b[1].remote && b[1].name == "origin/dev" && b[1].upstream.is_none());
        let log = "aaaaaaaaaaaa\x1fbbbb cccc\x1fHEAD -> main, tag: v1\x1fAna\x1fana@x.io\x1f2026-01-02T03:04:05+00:00\x1fSubject line\x1e\n1111111111\x1f\x1f\x1fBob\x1fb@x\x1f2026-01-01T00:00:00+00:00\x1fFirst\x1e\n";
        let l = parse_log(log);
        assert_eq!(l.len(), 2);
        assert_eq!(l[0].short, "aaaaaaa");
        assert_eq!(l[0].parents, ["bbbb", "cccc"]);
        assert_eq!(l[0].refs, ["HEAD -> main", "tag: v1"]);
        assert!(l[1].parents.is_empty() && l[1].refs.is_empty());
    }

    #[test]
    fn native_paths() {
        assert_eq!(native_path("C:/Users/me/repo"), "C:\\Users\\me\\repo");
        assert_eq!(native_path("/home/me/repo"), "/home/me/repo");
    }

    #[test]
    fn real_repository_roundtrip() {
        if Command::new("git").arg("--version").output().is_err() {
            return;
        }
        let dir = std::env::temp_dir().join(format!("kekenik-git-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let cwd = dir.to_string_lossy().to_string();
        let g = GitRunner::new("");
        assert_eq!(g.status(&cwd, &StatusOptions::default()).unwrap(), None);
        g.ok(&cwd, &["init", "-q", "-b", "main"], None).unwrap();
        g.ok(&cwd, &["config", "user.email", "t@t.io"], None).unwrap();
        g.ok(&cwd, &["config", "user.name", "Tester"], None).unwrap();
        std::fs::write(dir.join("a.txt"), "one\n").unwrap();
        let s = g.status(&cwd, &StatusOptions::default()).unwrap().unwrap();
        assert_eq!(s.untracked.len(), 1);
        assert!(g.diff(&cwd, Some("a.txt"), false, Some(3)).unwrap().contains("+one"));
        g.stage(&cwd, &["a.txt".to_string()]).unwrap();
        assert_eq!(g.commit(&cwd, "", false).is_err(), true);
        g.commit(&cwd, "Initial commit", false).unwrap();
        assert_eq!(g.commit(&cwd, "again", false).unwrap_err(), "nothing to commit");
        std::fs::write(dir.join("a.txt"), "two\n").unwrap();
        let s = g.status(&cwd, &StatusOptions::default()).unwrap().unwrap();
        assert_eq!(s.branch.as_deref(), Some("main"));
        assert_eq!(s.unstaged.len(), 1);
        g.stage(&cwd, &["a.txt".to_string()]).unwrap();
        g.unstage(&cwd, &["a.txt".to_string()]).unwrap();
        g.checkout(&cwd, "feature", true).unwrap();
        g.checkout(&cwd, "main", false).unwrap();
        let b = g.branches(&cwd).unwrap();
        assert!(b.iter().any(|x| x.name == "feature") && b.iter().any(|x| x.name == "main" && x.current));
        let log = g.log(&cwd, 10, true).unwrap();
        assert_eq!(log.len(), 1);
        assert_eq!(log[0].subject, "Initial commit");
        assert!(g.show(&cwd, &log[0].hash).unwrap().contains("+one"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
