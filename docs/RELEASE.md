# Windows portable releases

1. Open **Actions → Build Windows portable → Run workflow** and choose an optional version, the low-memory
   WebView2 hint, or release publication. Tag pushes (`v*`) also build automatically.
2. The `windows-portable` job runs `cargo check --locked`, core tests, then a Tauri 2 `--no-bundle` build for
   `x86_64-pc-windows-msvc`. A failed check uploads `cargo-check.log` as an artifact.
3. Download **kekenik-windows-portable** from the completed run. It contains the portable ZIP and its SHA256
   file. The folder contains `Kekenik Terminal.exe`, Explorer scripts, README and `KekenikData/`.
4. Verify on Windows PowerShell: `Get-FileHash .\Kekenik-Terminal-*.zip -Algorithm SHA256` and compare it
   with the `.sha256` file. The executable is unsigned; SmartScreen may show an unknown publisher.
5. Enable the optional `webview2-low-memory` Cargo feature only with the workflow input. It is off by default;
   other WebView2/Chromium flags are intentionally not enabled.
6. For CI failures, use Stage 08 with the failed step, compiler log and artifact name. Do not paste secrets.
