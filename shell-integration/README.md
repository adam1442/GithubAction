# Shell integration

Tiny scripts that make shells tell Kekenik Terminal where they are and when commands start / finish
(OSC 7, OSC 9;9, OSC 133). They are **not** injected yet — Stage 07 injects them when it spawns a profile
(`pwsh -NoExit -Command ". '<dir>/kekenik.ps1'"`, `bash --rcfile`, or `cmd /k PROMPT …`).

| file | shells | emits |
|---|---|---|
| `kekenik.ps1` | Windows PowerShell 5.1, PowerShell 7 | 133 A/B/C/D;code, 9;9 cwd; wraps `prompt` and `PSConsoleHostReadLine` |
| `kekenik.bash` | Git Bash, WSL, MSYS2 | 133 A/B/C/D;code, 9;9 (Git Bash via `cygpath -w`) or OSC 7 (WSL) |
| `kekenik-cmd.txt` | cmd.exe | 133 A/B/D (no exit code, no C), 9;9 cwd |

Sequences are terminated with BEL (`\a`) except the cmd line which uses ST. The frontend parser
(`src/terminal/shellIntegration.ts`) accepts both. Frontend behaviour: tab spinner while 133;C…133;D, git refresh on 133;D.
WSL note: OSC 7 carries a Linux path; the Rust side should map it to `\\wsl$\<distro>\…` before using it as a cwd for `git`.
