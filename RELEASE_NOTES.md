# GlassDock 0.2.0 - release notes

**Type: source release. No Windows binary is included** because none could be built or validated
in the release environment (see "Verification").

## Highlights
- Profiles with independent applications, layout, appearance and animation settings.
- Folder stacks: click a folder on the dock to browse it in a compact popup.
- Quick Search on a global shortcut (default `Ctrl+Alt+Space`).
- Optional recent applications; richer tray menu (lock, profiles, recents, double-click action).
- Tray-only mode, minimal background activity, safer configuration writes with automatic backup.
- Portable and per-user installed distributions (packaging script and Inno Setup installer).

## Upgrading
Settings written by 0.1.x are migrated automatically (schema 3 -> 4). Your current dock becomes
the "Default" profile. A newer-schema file is never overwritten silently (a backup copy is made).

## Verification
| Check | Result |
|---|---|
| `cargo fmt --check` | pass |
| `cargo test` (Linux host, core crate) | 222 passed, 0 failed |
| `cargo build --release` (Linux host) | pass (core + stub binary only) |
| `cargo clippy --all-targets` | runs; only style warnings, several pre-existing |
| `cargo check --target x86_64-pc-windows-msvc` | **not completed**: rustc was killed while checking the `windows` crate (2 GB sandbox) |
| Windows binary / runtime test | **not performed** |
| Benchmarks (CPU / RAM / GPU) | **not performed** (see docs/PERFORMANCE.md for a static audit) |

## Known limitations
See README.md "Known limitations". Most important: the Windows shell code has never been compiled
or run; expect to fix compile errors on the first Windows build.

## Requirements
Windows 10 1809+ (x86_64), Direct3D 11. Build: Rust stable, MSVC build tools, Windows SDK.
