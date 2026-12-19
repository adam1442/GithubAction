# Shell integration

Tiny scripts that make shells tell Kekenik Terminal where they are and when commands start / finish. The app extracts them to
`<KekenikData>/shell-integration/` (re-written whenever the embedded `kekenik-script-version` changes) and injects them when it spawns a profile.

| file | shells | emits |
|---|---|---|
| `kekenik.ps1` | Windows PowerShell 5.1, PowerShell 7 | 133 A/B/C/D;code · `9;9;"<FileSystem path>"` after every prompt · loads the user's profiles (see below) |
| `kekenik.bash` | Git Bash, WSL, MSYS2 | 133 A/B/C/D;code · OSC 7 (WSL: host = `$WSL_DISTRO_NAME`; Git Bash: MSYS path) · Git Bash also `9;9;"<pwd -W>"` |
| `kekenik-cmd.txt` | cmd.exe | 133 A/B/D · `9;9;$P` (via `PROMPT`) |

## PowerShell launch + profile loader
`pwsh -NoLogo -NoProfile -NoExit -Command ". ([scriptblock]::Create([IO.File]::ReadAllText('<dataDir>\shell-integration\kekenik.ps1')))"` with `KEKENIK_LOAD_PROFILES=1` and `KEKENIK_DATA_DIR=<dataDir>` (the script is loaded as text, so `$PSScriptRoot` is empty and ExecutionPolicy cannot block it).

`Invoke-KekenikProfileLoad` is dot-sourced (global scope) and dot-sources AllUsersAllHosts, AllUsersCurrentHost, CurrentUserAllHosts, CurrentUserCurrentHost in the normal order, under the normal ExecutionPolicy. Errors print one `Profile error in <path>: <message>` line and never prompt.
Only a profile that contains `Microsoft.WinGet.CommandNotFound` (the module whose WarmUp crashes PowerShell 7) is touched: its `Import-Module` / `ipmo` pipeline is replaced by `$null = $null` (AST, exact extents, line numbers kept; `Import-Module A, <module>` only swaps the module literal) in a sanitized copy `<data>\cache\profiles\<sha256>.ps1` (UTF-8 with BOM). Parse errors → line-based fallback (comments out only the line that has both `Import-Module` and the module name; never if that would break a block). AllSigned policy → original file. No command is ever redefined or proxied.
The OSC prompt wrapper installs *after* the profiles and wraps whatever `prompt` they defined (oh-my-posh style prompts that already emit `9;9` are not announced twice).

Tests: `DOTNET_SYSTEM_GLOBALIZATION_INVARIANT=1 pwsh -NoProfile -File shell-integration/tests/test-profile-load.ps1` (real child shells, stdin closed, 20 s timeout, asserts no `Supply values` prompt). The script itself avoids PowerShell-7-only syntax (5.1-safe).

Sequences use BEL (`\a`) except OSC 9;9 / OSC 7 from PowerShell and bash and the cmd line, which use ST (`ESC \`). The frontend parser (`src/terminal/cwd.ts`, `shellIntegration.ts`) accepts both.
