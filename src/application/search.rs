//! Quick-search ranking and the (lazy, bounded) Start-menu application list.
//!
//! * [`rank`] is a pure function: no I/O, no allocation per keystroke beyond the result vector
//!   and the lower-cased query, and it touches at most a few thousand short strings.
//! * [`scan_start_menu`] is **not** a background indexer. It is called once, on the first time the
//!   search window opens (and again only if the cached result is older than [`STALE_AFTER`]),
//!   walks at most [`MAX_DEPTH`] levels / [`MAX_ENTRIES`] shortcuts and then stops.

use std::path::{Path, PathBuf};
use std::time::Duration;

/// Cached Start-menu results are reused for this long.
pub const STALE_AFTER: Duration = Duration::from_secs(10 * 60);
/// Directory depth below each Start-menu root that is scanned.
pub const MAX_DEPTH: usize = 4;
/// Hard cap on collected shortcuts.
pub const MAX_ENTRIES: usize = 1500;
/// Results shown in the search window.
pub const MAX_RESULTS: usize = 8;

/// Where a candidate came from; used for the group label and for de-duplication.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// An item in the dock (carries its id so launching goes through the normal path).
    Dock(u64),
    /// A recently launched application.
    Recent,
    /// A Start-menu shortcut.
    StartMenu,
}

impl Source {
    pub fn label(self) -> &'static str {
        match self {
            Self::Dock(_) => "Dock",
            Self::Recent => "Recent",
            Self::StartMenu => "Start menu",
        }
    }
}

/// One searchable entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Candidate {
    pub label: String,
    pub target: PathBuf,
    pub source: Source,
}

/// Score of `query` against `text` (both already lower-case); `0` = no match.
fn score_text(query: &str, text: &str) -> u32 {
    if text == query {
        return 1000;
    }
    if text.starts_with(query) {
        return 800;
    }
    // Start of any word ("code" matches "Visual Studio Code").
    if text
        .split(|c: char| !c.is_alphanumeric())
        .any(|w| !w.is_empty() && w.starts_with(query))
    {
        return 600;
    }
    if text.contains(query) {
        return 400;
    }
    // Subsequence ("vsc" -> "visual studio code"), cheapest tier.
    let mut chars = text.chars();
    if query.chars().all(|q| chars.any(|c| c == q)) {
        return 150;
    }
    0
}

/// Ranks `candidates` against `query` and returns the indexes of the best `limit` matches.
///
/// * An empty query returns the first `limit` candidates in their given order (the caller puts
///   recent items first).
/// * Ties are broken by source priority (dock before recent before Start menu), then by shorter
///   label, then by original order, so results are stable while typing.
/// * Entries with the same target as an earlier, better entry are skipped.
pub fn rank(query: &str, candidates: &[Candidate], limit: usize) -> Vec<usize> {
    let query = query.trim().to_lowercase();
    if query.is_empty() {
        return dedupe(candidates, (0..candidates.len()).collect(), limit);
    }
    let mut scored: Vec<(u32, usize)> = candidates
        .iter()
        .enumerate()
        .filter_map(|(i, c)| {
            let label = score_text(&query, &c.label.to_lowercase());
            let stem = c
                .target
                .file_stem()
                .map(|s| score_text(&query, &s.to_string_lossy().to_lowercase()))
                .unwrap_or(0);
            // A file-name match counts a little less than a label match.
            let best = label.max(stem.saturating_sub(50));
            (best > 0).then_some((best, i))
        })
        .collect();
    let priority = |s: Source| match s {
        Source::Dock(_) => 0u8,
        Source::Recent => 1,
        Source::StartMenu => 2,
    };
    scored.sort_by(|(sa, a), (sb, b)| {
        sb.cmp(sa)
            .then(priority(candidates[*a].source).cmp(&priority(candidates[*b].source)))
            .then(candidates[*a].label.len().cmp(&candidates[*b].label.len()))
            .then(a.cmp(b))
    });
    dedupe(
        candidates,
        scored.into_iter().map(|(_, i)| i).collect(),
        limit,
    )
}

fn dedupe(candidates: &[Candidate], order: Vec<usize>, limit: usize) -> Vec<usize> {
    let mut seen = std::collections::HashSet::new();
    order
        .into_iter()
        .filter(|&i| seen.insert(candidates[i].target.to_string_lossy().to_lowercase()))
        .take(limit)
        .collect()
}

/// Collects `.lnk` / `.url` shortcuts below `roots` (bounded, no recursion into reparse points'
/// targets beyond the depth limit, errors on unreadable folders are skipped silently).
pub fn scan_start_menu(roots: &[PathBuf]) -> Vec<Candidate> {
    let mut out = Vec::new();
    for root in roots {
        walk(root, 0, &mut out);
        if out.len() >= MAX_ENTRIES {
            break;
        }
    }
    out.sort_by_cached_key(|c| c.label.to_lowercase());
    out
}

fn walk(dir: &Path, depth: usize, out: &mut Vec<Candidate>) {
    let Ok(read) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in read.flatten() {
        if out.len() >= MAX_ENTRIES {
            return;
        }
        let path = entry.path();
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_dir() {
            if depth < MAX_DEPTH {
                walk(&path, depth + 1, out);
            }
        } else if path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("lnk") || e.eq_ignore_ascii_case("url"))
            && let Some(stem) = path.file_stem()
        {
            let label = stem.to_string_lossy().into_owned();
            // Uninstallers and documentation links only add noise to an application launcher.
            let lower = label.to_lowercase();
            if lower.contains("uninstall") || lower.starts_with("readme") {
                continue;
            }
            out.push(Candidate {
                label,
                target: path,
                source: Source::StartMenu,
            });
        }
    }
}

/// Standard per-machine and per-user Start-menu folders.
pub fn start_menu_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    for (var, tail) in [
        ("ProgramData", r"Microsoft\Windows\Start Menu\Programs"),
        ("APPDATA", r"Microsoft\Windows\Start Menu\Programs"),
    ] {
        if let Some(base) = std::env::var_os(var).filter(|v| !v.is_empty()) {
            roots.push(PathBuf::from(base).join(tail));
        }
    }
    roots
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::utils::test_support::TempDir;

    fn c(label: &str, target: &str, source: Source) -> Candidate {
        Candidate {
            label: label.into(),
            target: PathBuf::from(target),
            source,
        }
    }

    fn labels(cands: &[Candidate], hits: &[usize]) -> Vec<String> {
        hits.iter().map(|&i| cands[i].label.clone()).collect()
    }

    #[test]
    fn tiers_are_ordered_exact_prefix_word_substring_subsequence() {
        let cands = vec![
            c("Notebook", r"C:\a\nb.lnk", Source::StartMenu),
            c("My Notes", r"C:\a\mn.lnk", Source::StartMenu),
            c("Notes", r"C:\a\n.lnk", Source::StartMenu),
            c("Footnotes", r"C:\a\fn.lnk", Source::StartMenu),
            c("N o t e s", r"C:\a\nos.lnk", Source::StartMenu),
        ];
        let hits = rank("notes", &cands, 10);
        assert_eq!(
            labels(&cands, &hits),
            ["Notes", "My Notes", "Footnotes", "N o t e s"]
        );
    }

    #[test]
    fn dock_items_win_ties_and_duplicates_collapse() {
        let cands = vec![
            c("Firefox", r"C:\ff.exe", Source::StartMenu),
            c("Firefox", r"C:\FF.exe", Source::Dock(3)),
            c("Firefox", r"C:\ff.exe", Source::Recent),
        ];
        let hits = rank("fire", &cands, 10);
        assert_eq!(
            hits,
            vec![1],
            "dock entry kept, same-target entries dropped"
        );
    }

    #[test]
    fn matches_file_stem_and_subsequences() {
        let cands = vec![
            c("Editor", r"C:\Tools\code.exe", Source::Dock(1)),
            c("Visual Studio Code", r"C:\vs.lnk", Source::StartMenu),
        ];
        assert_eq!(rank("code", &cands, 10).len(), 2);
        assert_eq!(rank("vsc", &cands, 10), vec![1]);
        assert!(rank("zzz", &cands, 10).is_empty());
    }

    #[test]
    fn empty_query_keeps_order_and_limit() {
        let cands: Vec<_> = (0..20)
            .map(|i| c(&format!("App {i}"), &format!(r"C:\{i}.exe"), Source::Recent))
            .collect();
        let hits = rank("  ", &cands, 5);
        assert_eq!(hits, vec![0, 1, 2, 3, 4]);
    }

    #[test]
    fn ranking_is_fast_enough_for_every_keystroke() {
        let cands: Vec<_> = (0..1500)
            .map(|i| {
                c(
                    &format!("Application number {i}"),
                    &format!(r"C:\{i}.lnk"),
                    Source::StartMenu,
                )
            })
            .collect();
        let start = std::time::Instant::now();
        for q in ["a", "app", "number 7", "zz"] {
            let _ = rank(q, &cands, MAX_RESULTS);
        }
        // Generous bound (debug build, shared CI machine): 4 queries over 1500 entries.
        assert!(
            start.elapsed() < Duration::from_millis(500),
            "{:?}",
            start.elapsed()
        );
    }

    #[test]
    fn start_menu_scan_is_bounded_and_filters_noise() {
        let dir = TempDir::new();
        let root = dir.path().join("Programs");
        std::fs::create_dir_all(root.join("Sub/Deep")).unwrap();
        for f in [
            "Alpha.lnk",
            "Sub/Beta.LNK",
            "Sub/Deep/Gamma.url",
            "Sub/Uninstall Alpha.lnk",
            "Sub/notes.txt",
        ] {
            std::fs::write(root.join(f), b"x").unwrap();
        }
        let found = scan_start_menu(&[root, dir.path().join("missing")]);
        let names: Vec<_> = found.iter().map(|c| c.label.as_str()).collect();
        assert_eq!(names, ["Alpha", "Beta", "Gamma"]);
        assert!(found.iter().all(|c| c.source == Source::StartMenu));
    }
}
