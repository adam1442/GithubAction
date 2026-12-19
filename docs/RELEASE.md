# Releasing the Windows portable build

The Windows exe is built by GitHub Actions (`.github/workflows/build-windows-portable.yml`, runner `windows-latest`, x64, MSVC, static CRT).

## Run it
1. Push the repository to GitHub (the whole tree: `src-tauri/`, `shell-integration/`, `scripts/windows/`, `src-tauri/Cargo.lock`).
2. **Actions → Build Windows portable → Run workflow.** Inputs:
   - `version` — label for the zip name (empty = `package.json` version, or the tag name for tag pushes).
   - `low_memory_hint` — builds with the cargo feature `webview2-low-memory` (experimental, default **off**): while the window is minimised/hidden WebView2's memory target is lowered, and restored when it is shown.
   - `release` — also create a GitHub Release (needs no extra secrets; the job has `contents: write`).
3. Pushing a tag `v*` (e.g. `git tag v0.7.0 && git push --tags`) builds and publishes a release automatically.

Pipeline: checkout → Node 20 (npm cache) → Rust stable + `x86_64-pc-windows-msvc` → rust-cache → `npm ci` → `npm run build:desktop` (typecheck + Vite, required by `generate_context!`)
→ **`cargo check --workspace --locked`** (fails early with readable errors) → `cargo test -p kekenik-core` → `npm run tauri -- build --no-bundle --target x86_64-pc-windows-msvc`
→ locate the exe, rename to `Kekenik Terminal.exe` → portable folder → zip + `.sha256` → artifacts (+ release).

## Download
Open the finished run → **Artifacts** → `kekenik-terminal-portable` (30 days). It contains `Kekenik-Terminal-<version>-win10-x64-portable.zip` and `…zip.sha256`.
Inside the zip: `Kekenik Terminal.exe`, `scripts/` (Explorer install/uninstall), `README-PORTABLE.txt`, `KekenikData/` (empty, created data lives here).
Releases (tag or `release: true`) attach the same two files.

## Verify the hash
```powershell
Get-FileHash .\Kekenik-Terminal-0.7.0-win10-x64-portable.zip -Algorithm SHA256
Get-Content  .\Kekenik-Terminal-0.7.0-win10-x64-portable.zip.sha256
```
Both hashes must match. The exe is **not code-signed**: SmartScreen shows "Unknown publisher" → *More info → Run anyway*.

## Cargo.lock
`src-tauri/Cargo.lock` is committed, so CI uses `--locked`. If it is ever missing the workflow warns, builds without `--locked` and uploads the generated `cargo-lock` artifact — commit it.

## When CI fails
1. Open the failed step. `cargo check` errors are printed in full; the **ci-logs** artifact has `cargo-check.log`, `cargo-test.log`, `tauri-build.log`.
2. Copy the *complete* error output of the first failing step and use **prompt 08 (CI fix)** with the Stage 07 zip + `HANDOFF.md` ("UNVERIFIED RUST" lists the files that were never compiled).
3. Re-run the workflow; `rust-cache` keeps repeated runs fast.

## Local build on Windows
Prerequisites: Rust (MSVC toolchain + VS Build Tools "Desktop development with C++"), Node 20, WebView2 runtime.
```powershell
npm ci
npm run tauri:build      # = tauri build --no-bundle  → src-tauri\target\release\kekenik-terminal.exe
npm run tauri:dev        # hot-reload dev window
cargo test -p kekenik-core   # run inside src-tauri
```
