# Kekenik Terminal — PowerShell shell integration (Windows PowerShell 5.1 and PowerShell 7+).
# Emits OSC 133 (A prompt start, B prompt end, C command executed, D;<exit code>) and OSC 9;9 (cwd).
# It WRAPS the existing `prompt` function, so user / starship / oh-my-posh prompts keep working.
# PSReadLine settings are not touched.
if ($global:__KekenikLoaded) { return }
$global:__KekenikLoaded = $true
$env:TERM_PROGRAM = 'Kekenik'

# ---------------------------------------------------------------------------------------------------------------
# Compatibility guard (KEKENIK_LOAD_PROFILES=1, set by Kekenik together with -NoProfile).
# The WinGet "command not found" module (Microsoft.WinGet.CommandNotFound) can kill PowerShell 7 a few seconds after
# start: its background WarmUp() throws COMException 0x800706BA on a thread-pool thread, which no try/catch can stop.
# Here the user's profiles are loaded exactly like PowerShell would (same order, global scope), but while a temporary
# Import-Module proxy silently skips that one module. The proxy is removed again afterwards.
# Limitations: Microsoft.PowerShell.Core\Import-Module (fully qualified) and `using module` bypass the proxy; an
# Import-Module call that lists the WinGet module together with other modules skips the whole call.
# ---------------------------------------------------------------------------------------------------------------
if ($env:KEKENIK_LOAD_PROFILES -eq '1') {
    Remove-Item Env:\KEKENIK_LOAD_PROFILES -ErrorAction SilentlyContinue
    $global:__KekenikRealImport = Get-Command -Name Import-Module -CommandType Cmdlet -ErrorAction SilentlyContinue
    if ($global:__KekenikRealImport) {
        function global:Import-Module {
            # Plain function (no param block): @args forwards named parameters, switches and positional values untouched.
            foreach ($a in $args) {
                foreach ($v in @($a)) {
                    if (($v -is [string]) -and ($v -like '*Microsoft.WinGet.CommandNotFound*')) { return }
                }
            }
            # Called from a function, Import-Module would import into that function's scope: profiles expect the global scope.
            $wantGlobal = $true
            foreach ($a in $args) { if (($a -is [string]) -and ($a -match '^-(Gl|Sc)')) { $wantGlobal = $false } }
            $caller = @(Get-PSCallStack)[1]
            if ($caller -and $caller.ScriptName -and ($caller.ScriptName -like '*.psm1')) { $wantGlobal = $false }
            if ($wantGlobal) { & $global:__KekenikRealImport @args -Global } else { & $global:__KekenikRealImport @args }
        }
    }
    foreach ($__kkProfile in @($PROFILE.AllUsersAllHosts, $PROFILE.AllUsersCurrentHost, $PROFILE.CurrentUserAllHosts, $PROFILE.CurrentUserCurrentHost)) {
        if ($__kkProfile -and (Test-Path -LiteralPath $__kkProfile)) {
            try { . $__kkProfile } catch { Write-Host "Profile error in ${__kkProfile}: $($_.Exception.Message)" -ForegroundColor Yellow }
        }
    }
    Remove-Item Function:\Import-Module -ErrorAction SilentlyContinue
    Remove-Variable -Name __KekenikRealImport, __kkProfile -Scope Global -ErrorAction SilentlyContinue
    Remove-Variable -Name __kkProfile -ErrorAction SilentlyContinue
}

# Shell integration switched off in Settings: the guard above is all that was needed.
if ($env:KEKENIK_NO_OSC -eq '1') {
    Remove-Item Env:\KEKENIK_NO_OSC -ErrorAction SilentlyContinue
    return
}
$env:KEKENIK_SHELL_INTEGRATION = '1'

$global:__KekenikOrigPrompt = $function:prompt
$global:__KekenikFirstPrompt = $true

function global:prompt {
    # Must be the first statements: they read the state of the command that just ran.
    $lastOk = $?
    $lastCode = if ($lastOk) { 0 } elseif ($null -ne $global:LASTEXITCODE -and $global:LASTEXITCODE -ne 0) { $global:LASTEXITCODE } else { 1 }
    $esc = [char]27
    $bel = [char]7
    $seq = ''
    if (-not $global:__KekenikFirstPrompt) { $seq += "$esc]133;D;$lastCode$bel" }
    $global:__KekenikFirstPrompt = $false
    $loc = $executionContext.SessionState.Path.CurrentLocation
    if ($loc.Provider.Name -eq 'FileSystem') { $seq += "$esc]9;9;`"$($loc.ProviderPath)`"$bel" }
    $seq += "$esc]133;A$bel"
    $inner = if ($global:__KekenikOrigPrompt) { & $global:__KekenikOrigPrompt } else { "PS $($loc.Path)> " }
    $global:LASTEXITCODE = $lastCode   # the wrapped prompt must not change what the user sees in $LASTEXITCODE
    "$seq$inner$esc]133;B$bel"
}

# OSC 133;C (command executed) — wrap ReadLine only when PSReadLine exposes the expected overload.
if (Get-Module PSReadLine) {
    $rl = [Microsoft.PowerShell.PSConsoleReadLine]
    $three = $rl.GetMethod('ReadLine', [type[]]@([System.Management.Automation.Runspaces.Runspace], [System.Management.Automation.EngineIntrinsics], [bool]))
    $two = $rl.GetMethod('ReadLine', [type[]]@([System.Management.Automation.Runspaces.Runspace], [System.Management.Automation.EngineIntrinsics]))
    if ($three) {
        function global:PSConsoleHostReadLine {
            $ok = $?
            $line = [Microsoft.PowerShell.PSConsoleReadLine]::ReadLine($Host.Runspace, $ExecutionContext, $ok)
            [Console]::Write("$([char]27)]133;C$([char]7)")
            $line
        }
    } elseif ($two) {
        function global:PSConsoleHostReadLine {
            $line = [Microsoft.PowerShell.PSConsoleReadLine]::ReadLine($Host.Runspace, $ExecutionContext)
            [Console]::Write("$([char]27)]133;C$([char]7)")
            $line
        }
    }
}
