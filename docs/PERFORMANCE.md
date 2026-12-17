# Performance audit (Agent 04)

**Runtime benchmarking was NOT performed.** The audit environment was a Linux sandbox (2 GB RAM,
2 vCPU); GlassDock's GUI only runs on Windows, and no Windows machine was available. There are
therefore **no CPU, RAM, GPU or frame-time measurements** in this document, and none should be
quoted from it. What follows is a *static* audit of the source: where work can happen, and what was
done to make sure it only happens in response to events.

## How to measure on a Windows 10 laptop (not yet done)

1. `cargo build --release`, run `target\release\glassdock.exe` with the dock visible and idle.
2. Task Manager > Details: note CPU %, Working Set and Threads after 5 minutes idle.
3. Optional: Performance Monitor counters `\Process(glassdock)\% Processor Time`,
   `\Process(glassdock)\Working Set - Private`, `\GPU Engine(*glassdock*)\Utilization Percentage`.
4. Repeat with Performance mode, magnification on/off, and with the search/stack popups open.
5. Record hardware, Windows build, build type, duration and method next to the numbers.

## Static audit results

| Topic | Finding |
|---|---|
| Idle CPU | No periodic timers exist. All `timer()` calls are one-shot debounces armed by a user event (drag settle 250-350 ms, bounds-echo 120 ms, display-change 300 ms, save debounce 500 ms). The auto-hide timer exists only while auto-hide is enabled and a hide/reveal is pending. |
| Continuous rendering | `Timeline::end_frame()` returns `true` only while a channel is moving; otherwise no `on_next_frame` is registered and nothing is redrawn (Agent 03). The new pop-ups render only on input events. |
| Event processing | Tray, display-change and the new global hot key are Win32 window messages forwarded through one unbounded channel to a single GPUI task: no polling, no extra thread. The hot key uses `RegisterHotKey` on the existing tray window. |
| Background threads | GlassDock creates none itself. Work is sent to GPUI's background executor only for: icon extraction, config writes, launching, the one-time Start-menu scan, the optional icon-cache prune. |
| Filesystem scans | Folder stacks: one `stat` per click when cached; one bounded `read_dir` (<= 5000 entries) otherwise; LRU cache of 6 folders; cache cleared when stack settings change. Start menu: scanned once per session (re-scanned only after 10 min when the search opens again), depth <= 4, <= 1500 entries, skipped entirely with *Minimal background activity*. No file watchers. |
| Icon loading | Disk + memory cache keyed by source/size/mtime (Agent 02); pop-ups use no shell icons at all. |
| Pointer movement | Magnification retargets existing animation channels (no restart storm, Agent 03B). No per-move allocation was added by Agent 04. |
| Window visibility | The dock window is created lazily (not at all in tray-only mode until the dock is shown). Search / stack windows are created on demand and destroyed on close or deactivation. |
| Recent list | Written only when it actually changes (re-launching the newest entry is a no-op); disabled by default. |
| Config writes | Debounced while dragging, background thread otherwise, synchronous only on exit. One extra file copy (`.bak`) per save. |
| Dependencies | Unchanged: `serde`, `serde_json`, `thiserror`, `tracing`, `tracing-subscriber` (minimal features), `futures` (std only), plus GPUI and `windows` on Windows. Agent 04 added **no** crates. |
| Performance mode | No frost layers, no reflection, capped shadow, shortened animations, softer magnification (Agent 03). `Minimal background activity` adds: no icon-cache prune, no Start-menu scan. |

## Known costs / risks (unmeasured)

* GPUI keeps a Direct3D 11 swap chain alive for the dock window; its idle GPU cost on old
  integrated GPUs is unknown.
* The transparent (DirectComposition) dock window may cost more than an opaque one on some drivers.
* Opening a huge folder on a slow share blocks the UI thread for the duration of one bounded read.
