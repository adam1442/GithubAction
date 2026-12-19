use crate::types::*;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;
use wait_timeout::ChildExt;

fn a(values: &[&str]) -> Vec<String> { values.iter().map(|v| (*v).to_string()).collect() }

struct GitOutput { status: std::process::ExitStatus, stdout: Vec<u8>, stderr: Vec<u8> }

fn failure(output: &GitOutput) -> String {
    String::from_utf8_lossy(&output.stderr).lines().find(|l| !l.trim().is_empty()).unwrap_or("git command failed").to_string()
}

fn run_git(cwd: &str, config: &GitConfig, args: Vec<String>, input: Option<&str>) -> Result<GitOutput, String> {
    let executable = if config.executable_path.trim().is_empty() { "git" } else { config.executable_path.trim() };
    let mut command = Command::new(executable);
    command.current_dir(cwd)
        .arg("--no-optional-locks")
        .arg("-c").arg("core.quotepath=false")
        .arg("-c").arg("color.ui=never")
        .arg("-c").arg("i18n.logOutputEncoding=UTF-8")
        .args(args)
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GCM_INTERACTIVE", "never")
        .env("LC_ALL", "C")
        .stdout(Stdio::piped()).stderr(Stdio::piped());
    command.stdin(if input.is_some() { Stdio::piped() } else { Stdio::null() });
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    let mut child = command.spawn().map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound { "Git executable not found (Settings → Git)".into() }
        else { format!("Could not start Git: {e}") }
    })?;
    let mut stdout = child.stdout.take().ok_or("Could not capture Git stdout")?;
    let mut stderr = child.stderr.take().ok_or("Could not capture Git stderr")?;
    let out_thread = std::thread::spawn(move || { let mut v = Vec::new(); stdout.read_to_end(&mut v).map(|_| v) });
    let err_thread = std::thread::spawn(move || { let mut v = Vec::new(); stderr.read_to_end(&mut v).map(|_| v) });
    if let Some(text) = input {
        if let Some(mut stdin) = child.stdin.take() {
            stdin.write_all(text.as_bytes()).map_err(|e| format!("Could not write Git input: {e}"))?;
        }
    }
    let waited = child.wait_timeout(Duration::from_secs(10)).map_err(|e| format!("Git wait failed: {e}"))?;
    let timed_out = waited.is_none();
    if timed_out { let _ = child.kill(); }
    let status = child.wait().map_err(|e| format!("Git wait failed: {e}"))?;
    let stdout = out_thread.join().map_err(|_| "Git stdout reader failed")?.map_err(|e| e.to_string())?;
    let stderr = err_thread.join().map_err(|_| "Git stderr reader failed")?.map_err(|e| e.to_string())?;
    if timed_out { return Err("git timed out after 10 s".into()); }
    Ok(GitOutput { status, stdout, stderr })
}

fn root(cwd: &str, config: &GitConfig) -> Result<Option<String>, String> {
    let output = run_git(cwd, config, a(&["rev-parse", "--show-toplevel"]), None)?;
    if !output.status.success() { return Ok(None); }
    let value = String::from_utf8_lossy(&output.stdout).trim().to_string();
    Ok(if value.is_empty() { None } else { Some(value) })
}
fn require_root(cwd: &str, config: &GitConfig) -> Result<String, String> { root(cwd, config)?.ok_or_else(|| "Not a git repository".into()) }
fn checked(output: GitOutput) -> Result<String, String> {
    if output.status.success() { Ok(String::from_utf8_lossy(&output.stdout).into_owned()) } else { Err(failure(&output)) }
}

fn kind_for(xy: &str) -> String {
    if xy.contains('U') || xy == "AA" || xy == "DD" { "conflicted".into() }
    else if xy.contains('R') || xy.contains('C') { "renamed".into() }
    else if xy.contains('T') { "typechange".into() }
    else if xy.contains('D') { "deleted".into() }
    else if xy.contains('A') { "added".into() }
    else { "modified".into() }
}

fn push_change(status: &mut GitStatus, change: GitFileChange, limit: Option<usize>, seen: &mut usize, dropped: &mut usize) {
    *seen += 1;
    if limit.is_some_and(|n| *seen > n) { *dropped += 1; return; }
    if change.index == "?" { status.untracked.push(change); return; }
    if change.kind == "conflicted" { status.conflicted.push(change); return; }
    if change.index != " " { status.staged.push(change.clone()); }
    if change.worktree != " " { status.unstaged.push(change); }
}

fn parse_status(root_path: &str, text: &str, limit: Option<usize>) -> GitStatus {
    let mut status = GitStatus {
        root: root_path.into(), branch: None, upstream: None, ahead: 0, behind: 0, detached: false,
        staged: vec![], unstaged: vec![], untracked: vec![], conflicted: vec![], stash_count: 0,
        operation: None, head: None, truncated: None,
    };
    let records: Vec<&str> = text.split('\0').collect();
    let mut i = 0;
    let mut seen = 0;
    let mut dropped = 0;
    while i < records.len() {
        let record = records[i];
        i += 1;
        if record.is_empty() { continue; }
        if let Some(header) = record.strip_prefix("# ") {
            if let Some((key, value)) = header.split_once(' ') {
                match key {
                    "branch.oid" => { if value.starts_with("(initial)") { status.head = None; } },
                    "branch.head" => {
                        if value == "(detached)" { status.detached = true; }
                        else { status.branch = Some(value.into()); }
                    }
                    "branch.upstream" => status.upstream = Some(value.into()),
                    "branch.ab" => {
                        let mut parts = value.split_whitespace();
                        if let Some(v) = parts.next().and_then(|v| v.strip_prefix('+')).and_then(|v| v.parse().ok()) { status.ahead = v; }
                        if let Some(v) = parts.next().and_then(|v| v.strip_prefix('-')).and_then(|v| v.parse().ok()) { status.behind = v; }
                    }
                    _ => {}
                }
            }
            continue;
        }
        let fields: Vec<&str> = record.split_whitespace().collect();
        match fields.first().copied() {
            Some("1") | Some("u") if fields.len() >= 9 => {
                let xy = fields[1].chars().map(|c| if c == '.' { ' ' } else { c }).collect::<String>();
                let path = fields.last().unwrap_or(&"").to_string();
                let kind = if fields[0] == "u" { "conflicted".into() } else { kind_for(&xy) };
                push_change(&mut status, GitFileChange { path, orig_path: None, index: xy.chars().next().unwrap_or(' ').to_string(), worktree: xy.chars().nth(1).unwrap_or(' ').to_string(), kind }, limit, &mut seen, &mut dropped);
            }
            Some("2") if fields.len() >= 10 => {
                let xy = fields[1].chars().map(|c| if c == '.' { ' ' } else { c }).collect::<String>();
                let path = fields.last().unwrap_or(&"").to_string();
                let orig_path = records.get(i).map(|v| (*v).to_string());
                if orig_path.is_some() { i += 1; }
                push_change(&mut status, GitFileChange { path, orig_path, index: xy.chars().next().unwrap_or(' ').to_string(), worktree: xy.chars().nth(1).unwrap_or(' ').to_string(), kind: kind_for(&xy) }, limit, &mut seen, &mut dropped);
            }
            Some("?") => {
                let path = record.strip_prefix("?").unwrap_or(record).trim_start().to_string();
                push_change(&mut status, GitFileChange { path, orig_path: None, index: "?".into(), worktree: "?".into(), kind: "untracked".into() }, limit, &mut seen, &mut dropped);
            }
            _ => {}
        }
    }
    if dropped > 0 { status.truncated = Some(dropped); }
    status
}

fn git_path(cwd: &str, config: &GitConfig, name: &str) -> Option<PathBuf> {
    let output = run_git(cwd, config, a(&["rev-parse", "--git-path", name]), None).ok()?;
    if !output.status.success() { return None; }
    let path = PathBuf::from(String::from_utf8_lossy(&output.stdout).trim());
    Some(if path.is_absolute() { path } else { Path::new(cwd).join(path) })
}
fn stash_count(cwd: &str, config: &GitConfig) -> usize {
    git_path(cwd, config, "logs/refs/stash").and_then(|p| std::fs::read_to_string(p).ok())
        .map(|s| s.lines().count()).unwrap_or(0)
}
fn operation(cwd: &str, config: &GitConfig) -> Option<String> {
    let dir = git_path(cwd, config, "")?;
    let dir = if dir.is_dir() { dir } else { Path::new(cwd).join(dir) };
    for (file, name) in [("MERGE_HEAD", "merge"), ("CHERRY_PICK_HEAD", "cherry-pick"), ("BISECT_LOG", "bisect")] {
        if dir.join(file).exists() { return Some(name.into()); }
    }
    if dir.join("rebase-merge").is_dir() || dir.join("rebase-apply").is_dir() { Some("rebase".into()) } else { None }
}

pub fn status(cwd: &str, opts: &GitStatusOptions, config: &GitConfig) -> Result<Option<GitStatus>, String> {
    let Some(root_path) = root(cwd, config)? else { return Ok(None); };
    let untracked = opts.untracked.as_deref().unwrap_or("normal");
    if !["normal", "all", "no"].contains(&untracked) { return Err("Invalid untracked mode".into()); }
    let mut args = a(&["status", "--porcelain=v2", "-b", "-z", &format!("--untracked-files={untracked}")]);
    if opts.ignore_submodules.unwrap_or(config.ignore_submodules) { args.push("--ignore-submodules=all".into()); }
    let output = run_git(cwd, config, args, None)?;
    if !output.status.success() { return Err(failure(&output)); }
    let text = String::from_utf8_lossy(&output.stdout);
    let limit = opts.limit.or(config.max_files);
    let mut result = parse_status(&root_path, &text, limit);
    // The oid header is needed for detached HEAD's short hash.
    if result.detached {
        if let Some(oid) = text.lines().find_map(|l| l.strip_prefix("# branch.oid ")) { result.head = Some(oid.chars().take(7).collect()); }
        else if let Some(oid) = text.split("\u{0}").find_map(|r| r.strip_prefix("# branch.oid ")) { result.head = Some(oid.chars().take(7).collect()); }
    }
    result.stash_count = stash_count(cwd, config);
    result.operation = operation(cwd, config);
    Ok(Some(result))
}

fn track_numbers(track: &str) -> (Option<u32>, Option<u32>) {
    let mut ahead = None; let mut behind = None;
    for part in track.split(',') {
        let p = part.trim();
        if let Some(v) = p.strip_prefix("ahead ").and_then(|v| v.parse().ok()) { ahead = Some(v); }
        if let Some(v) = p.strip_prefix("behind ").and_then(|v| v.parse().ok()) { behind = Some(v); }
    }
    (ahead, behind)
}

pub fn branches(cwd: &str, config: &GitConfig) -> Result<Vec<GitBranchInfo>, String> {
    require_root(cwd, config)?;
    let format = "%(HEAD)%00%(refname)%00%(refname:short)%00%(upstream:short)%00%(upstream:track,nobracket)%00%(contents:subject)";
    let output = run_git(cwd, config, a(&["branch", "--all", &format!("--format={format}")]), None)?;
    let text = checked(output)?;
    let mut result = Vec::new();
    for line in text.lines() {
        let f: Vec<&str> = line.split('\0').collect();
        if f.len() < 6 || f[1].is_empty() || f[1] == "HEAD" { continue; }
        let (ahead, behind) = track_numbers(f[4]);
        result.push(GitBranchInfo { name: f[2].into(), current: f[0] == "*", remote: f[1].starts_with("refs/remotes/"),
            upstream: if f[3].is_empty() { None } else { Some(f[3].into()) }, ahead, behind,
            subject: if f[5].is_empty() { None } else { Some(f[5].into()) } });
    }
    Ok(result)
}

pub fn log(cwd: &str, limit: usize, opts: &GitLogOptions, config: &GitConfig) -> Result<Vec<GitLogEntry>, String> {
    require_root(cwd, config)?;
    let mut args = a(&["log", "--format=%H%x1f%P%x1f%D%x1f%an%x1f%ae%x1f%aI%x1f%s%x1e", "--date-order", "-n", &limit.to_string()]);
    if opts.all.unwrap_or(false) { args.extend(a(&["--all", "--exclude=refs/stash"])); }
    let text = checked(run_git(cwd, config, args, None)?)?;
    let mut result = Vec::new();
    for record in text.split('\u{1e}') {
        let record = record.trim_matches(['\r', '\n']);
        if record.is_empty() { continue; }
        let f: Vec<&str> = record.split('\u{1f}').collect();
        if f.len() < 7 { continue; }
        result.push(GitLogEntry { hash: f[0].into(), short: f[0].chars().take(7).collect(),
            parents: f[1].split_whitespace().map(str::to_string).collect(),
            refs: if f[2].is_empty() { vec![] } else { f[2].split(", ").map(str::to_string).collect() },
            author: f[3].into(), email: if f[4].is_empty() { None } else { Some(f[4].into()) }, date: f[5].into(), subject: f[6].into() });
    }
    Ok(result)
}

pub fn diff(cwd: &str, path: Option<&str>, staged: bool, opts: &GitDiffOptions, config: &GitConfig) -> Result<String, String> {
    require_root(cwd, config)?;
    let context = opts.context.map(|n| format!("-U{n}")).unwrap_or_else(|| "-U3".into());
    let mut args = a(&["diff", "--no-color", "--no-ext-diff"]);
    if staged { args.push("--cached".into()); }
    args.push(context.clone());
    let mut no_index = false;
    if let Some(path) = path {
        let tracked = run_git(cwd, config, a(&["ls-files", "--error-unmatch", "--", path]), None).map(|o| o.status.success()).unwrap_or(false);
        if !tracked {
            no_index = true;
            args = a(&["diff", "--no-color", "--no-ext-diff", "--no-index", &context]);
            #[cfg(windows)] args.push("NUL".into());
            #[cfg(not(windows))] args.push("/dev/null".into());
        }
        args.push("--".into()); args.push(path.into());
    }
    let output = run_git(cwd, config, args, None)?;
    if output.status.success() || (no_index && output.status.code() == Some(1)) { Ok(String::from_utf8_lossy(&output.stdout).into_owned()) }
    else { Err(failure(&output)) }
}

pub fn stage(cwd: &str, paths: &[String], config: &GitConfig) -> Result<(), String> {
    require_root(cwd, config)?;
    let mut args = a(&["add", "-A", "--"]); args.extend_from_slice(paths);
    checked(run_git(cwd, config, args, None)?).map(|_| ())
}
pub fn unstage(cwd: &str, paths: &[String], config: &GitConfig) -> Result<(), String> {
    require_root(cwd, config)?;
    let mut args = a(&["restore", "--staged", "--"]); args.extend_from_slice(paths);
    let first = run_git(cwd, config, args, None)?;
    if first.status.success() { return Ok(()); }
    let mut args = a(&["rm", "--cached", "-r", "--"]); args.extend_from_slice(paths);
    checked(run_git(cwd, config, args, None)?).map(|_| ())
}
pub fn commit(cwd: &str, message: &str, amend: bool, config: &GitConfig) -> Result<(), String> {
    require_root(cwd, config)?;
    let mut args = a(&["commit"]); if amend { args.push("--amend".into()); } args.extend(a(&["-F", "-"]));
    let output = run_git(cwd, config, args, Some(message))?;
    if output.status.success() { return Ok(()); }
    let error = failure(&output);
    if error.to_lowercase().contains("nothing to commit") { Err("nothing to commit".into()) } else { Err(error) }
}
pub fn checkout(cwd: &str, reference: &str, opts: &GitCheckoutOptions, config: &GitConfig) -> Result<(), String> {
    require_root(cwd, config)?;
    let mut args = a(&["checkout"]);
    if opts.create.unwrap_or(false) { args.extend(a(&["-b", reference])); }
    else if reference.starts_with("origin/") { args.extend(a(&["--track", reference])); }
    else {
        let tag = format!("refs/tags/{reference}");
        let is_tag = run_git(cwd, config, a(&["show-ref", "--verify", "--quiet", &tag]), None).map(|o| o.status.success()).unwrap_or(false);
        let local = format!("refs/heads/{reference}");
        let is_local = run_git(cwd, config, a(&["show-ref", "--verify", "--quiet", &local]), None).map(|o| o.status.success()).unwrap_or(false);
        if is_tag || (!is_local && run_git(cwd, config, a(&["rev-parse", "--verify", &format!("{reference}^{{commit}}")]), None).map(|o| o.status.success()).unwrap_or(false)) {
            args.extend(a(&["--detach", reference]));
        } else { args.push(reference.into()); }
    }
    checked(run_git(cwd, config, args, None)?).map(|_| ())
}
pub fn show(cwd: &str, hash: &str, config: &GitConfig) -> Result<String, String> {
    require_root(cwd, config)?;
    checked(run_git(cwd, config, a(&["show", "--format=", "--no-color", "--no-ext-diff", "--patch", hash]), None)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parses_porcelain_v2() {
        let text = "# branch.oid 1234567890\0# branch.head main\0# branch.ab +2 -1\0 1 .M .N... 1 1 1 1 1 file.txt\0? new.txt\0";
        let s = parse_status("C:\\repo", text, None);
        assert_eq!(s.branch.as_deref(), Some("main"));
        assert_eq!(s.ahead, 2); assert_eq!(s.behind, 1);
        assert_eq!(s.unstaged.len(), 1); assert_eq!(s.untracked.len(), 1);
    }
    #[test]
    fn track_numbers_parse() { assert_eq!(track_numbers("ahead 2, behind 1"), (Some(2), Some(1))); }
}
