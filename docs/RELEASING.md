# Releasing GlassDock

Version: set `version` in `Cargo.toml` (currently **0.2.0**); `APP_VERSION` and the installer take
it from there. Add an entry to `CHANGELOG.md` and `RELEASE_NOTES.md`.

## 1. Verify (on Windows 10/11 x64 with Rust stable + MSVC build tools + Windows SDK)

```powershell
cargo fmt --check
cargo test
cargo build --release
```

Then run the manual checklist in `HANDOFF.md` (section "Windows runtime checklist"). Do not publish
a binary that has not been through it.

## 2. Portable ZIP

```powershell
powershell -ExecutionPolicy Bypass -File scripts\package-windows.ps1
```

Produces `dist\GlassDock-<version>-portable-x64.zip` containing `glassdock.exe`, an empty
`portable.flag`, `README.md`, `LICENSE`, `RELEASE_NOTES.md`. No administrator rights are needed to
unzip or run it. Data is stored in `GlassDockData\` next to the exe.

## 3. Installer (optional)

Install [Inno Setup 6](https://jrsoftware.org/isinfo.php) and either let the script above build it
(it calls `ISCC.exe` when found) or run `ISCC installer\glassdock.iss`. The installer:

* installs per user to `%LOCALAPPDATA%\Programs\GlassDock` (no administrator rights),
* offers an optional "Start with Windows" task (writes the same per-user `Run` value the app uses),
* removes the startup entry on uninstall by running `glassdock.exe --remove-startup`, deletes the
  program files, and **keeps** `%APPDATA%\GlassDock` (your settings) unless you delete it.

## 4. Source archive

Exclude `target/`, `dist/`, `.git/`, editor folders and logs. Include `Cargo.toml`, `Cargo.lock`,
`src/`, `docs/`, `installer/`, `scripts/`, `config-examples/`, the Markdown files and `LICENSE`.

## 5. Uninstall (manual / portable)

* Turn off *Start with Windows* in Settings first, or run `glassdock.exe --remove-startup`.
* Delete the folder (portable) or `%APPDATA%\GlassDock` and `%LOCALAPPDATA%\GlassDock` (installed).
