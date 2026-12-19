# Kekenik Terminal — PowerShell shell integration (Windows PowerShell 5.1 and PowerShell 7+).
# Emits OSC 133 (A prompt start, B prompt end, C command executed, D;<exit code>) and OSC 9;9 (cwd).
# It WRAPS the existing `prompt` function, so user / starship / oh-my-posh prompts keep working.
# PSReadLine settings are not touched.
if ($global:__KekenikLoaded) { return }
$global:__KekenikLoaded = $true
$env:TERM_PROGRAM = 'Kekenik'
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
