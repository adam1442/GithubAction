# kekenik-script-version: 3
# Kekenik Terminal — PowerShell shell integration (Windows PowerShell 5.1 and PowerShell 7+).
# Emits OSC 133 (A prompt start, B prompt end, C command executed, D;<exit code>) and OSC 9;9 (cwd, FileSystem paths only).
# It WRAPS the existing `prompt` function, so user / starship / oh-my-posh prompts keep working.
# PSReadLine settings are not touched. No built-in command is ever redefined or proxied.
# Keep this file free of PowerShell-7-only syntax (no ??, ?., ternary, &&, ||, -AsHashtable, -AsByteStream).
# Loaded as text through [scriptblock]::Create (Kekenik passes the data dir in KEKENIK_DATA_DIR because
# $PSScriptRoot / $PSCommandPath are empty here).
if ($global:__KekenikLoaded) { return }
$global:__KekenikLoaded = $true
$env:TERM_PROGRAM = 'Kekenik'

# ---------------------------------------------------------------------------------------------------------------
# Profile loader (KEKENIK_LOAD_PROFILES=1, set by Kekenik together with -NoProfile).
# The WinGet "command not found" module (Microsoft.WinGet.CommandNotFound) can kill PowerShell 7 a few seconds after
# start (WarmUp() throws COMException 0x800706BA on a thread-pool thread). Profiles are loaded exactly like PowerShell
# would (same order, global scope, normal ExecutionPolicy) — except that the statement which imports that one module
# is neutralized in a sanitized copy (AST based; line based fallback). Profiles that do not mention the module are
# dot-sourced from their original path, untouched.
# ---------------------------------------------------------------------------------------------------------------
function global:__kekenik_Sanitize {
    param([string]$Path, [string]$CacheDir)
    $needle = 'Microsoft.WinGet.CommandNotFound'
    $text = [System.IO.File]::ReadAllText($Path)
    if ($text.IndexOf($needle, [System.StringComparison]::OrdinalIgnoreCase) -lt 0) { return $Path }
    $policy = ''
    try { $policy = [string](Get-ExecutionPolicy) } catch { $policy = '' }
    if ($policy -eq 'AllSigned') { return $Path }   # a modified copy would never run: best effort, load the original

    $ast = $null; $tokens = $null; $errors = $null
    $ast = [System.Management.Automation.Language.Parser]::ParseInput($text, [ref]$tokens, [ref]$errors)
    $origErrors = @($errors).Count
    $names = @('import-module', 'ipmo')
    $newText = $null

    if ($origErrors -eq 0) {
        $cands = New-Object System.Collections.ArrayList
        $pipes = $ast.FindAll({ param($n) $n -is [System.Management.Automation.Language.PipelineAst] }, $true)
        foreach ($pl in $pipes) {
            $hit = $false
            foreach ($el in $pl.PipelineElements) {
                if ($el -isnot [System.Management.Automation.Language.CommandAst]) { continue }
                $cn = $el.GetCommandName()
                if (-not $cn) { continue }
                $i = $cn.LastIndexOfAny([char[]]@([char]'\', [char]'/'))
                if ($i -ge 0) { $cn = $cn.Substring($i + 1) }
                if ($names -contains $cn.ToLowerInvariant()) { $hit = $true }
            }
            if ($hit -and ($pl.Extent.Text.IndexOf($needle, [System.StringComparison]::OrdinalIgnoreCase) -ge 0)) {
                [void]$cands.Add(@($pl.Extent.StartOffset, $pl.Extent.EndOffset, $pl))
            }
        }
        # keep outermost candidates only
        $sorted = @($cands | Sort-Object { $_[0] }, { - $_[1] })
        $kept = New-Object System.Collections.ArrayList
        $lastEnd = -1
        foreach ($c in $sorted) {
            if ($c[0] -ge $lastEnd) { [void]$kept.Add($c); $lastEnd = $c[1] }
        }
        $edits = New-Object System.Collections.ArrayList   # start, end, replacement
        foreach ($c in $kept) {
            $pl = $c[2]
            $mixed = $null
            # "Import-Module A, Microsoft.WinGet.CommandNotFound": swap only the module literal, A still loads
            if ($pl.PipelineElements.Count -eq 1) {
                $arrays = $pl.FindAll({ param($n) $n -is [System.Management.Automation.Language.ArrayLiteralAst] }, $true)
                foreach ($arr in $arrays) {
                    foreach ($e in $arr.Elements) {
                        if (($e -is [System.Management.Automation.Language.StringConstantExpressionAst]) -and ($e.Value.IndexOf($needle, [System.StringComparison]::OrdinalIgnoreCase) -ge 0) -and ($arr.Elements.Count -gt 1)) {
                            $mixed = $e
                        }
                    }
                }
            }
            if ($mixed) {
                [void]$edits.Add(@($mixed.Extent.StartOffset, $mixed.Extent.EndOffset, "'Microsoft.PowerShell.Utility'"))
            } else {
                $orig = $text.Substring($c[0], $c[1] - $c[0])
                $nl = ''
                foreach ($m in [regex]::Matches($orig, "\r?\n")) { $nl += $m.Value }
                [void]$edits.Add(@($c[0], $c[1], ('$null = $null' + $nl)))
            }
        }
        if ($edits.Count -gt 0) {
            $work = $text
            foreach ($e in @($edits | Sort-Object { $_[0] } -Descending)) {
                $work = $work.Remove($e[0], $e[1] - $e[0]).Insert($e[0], $e[2])
            }
            $chk = $null; $chkErr = $null
            [void][System.Management.Automation.Language.Parser]::ParseInput($work, [ref]$chk, [ref]$chkErr)
            if (@($chkErr).Count -eq 0) { $newText = $work }
        }
    }

    if ($null -eq $newText) {
        # conservative fallback: comment out only the physical line(s) that contain Import-Module / ipmo AND the module name
        $lines = [regex]::Split($text, "(?<=\n)")
        $changed = $false
        for ($k = 0; $k -lt $lines.Count; $k++) {
            $ln = $lines[$k]
            if (($ln.IndexOf($needle, [System.StringComparison]::OrdinalIgnoreCase) -ge 0) -and ($ln -match '(?i)(^|[^\w-])(Import-Module|ipmo)([^\w-]|$)')) {
                $lines[$k] = '# [Kekenik] ' + $ln
                $changed = $true
            }
        }
        if (-not $changed) { return $Path }
        $work = -join $lines
        if ($origErrors -eq 0) {
            $chk = $null; $chkErr = $null
            [void][System.Management.Automation.Language.Parser]::ParseInput($work, [ref]$chk, [ref]$chkErr)
            if (@($chkErr).Count -gt 0) { return $Path }   # commenting the line broke a block: leave the file alone
        }
        $newText = $work
    }

    $sha = [System.Security.Cryptography.SHA256]::Create()
    $hash = [System.BitConverter]::ToString($sha.ComputeHash([System.Text.Encoding]::UTF8.GetBytes($Path + "`n" + $text))).Replace('-', '').ToLowerInvariant()
    $sha.Dispose()
    $out = [System.IO.Path]::Combine($CacheDir, $hash + '.ps1')
    if (-not [System.IO.File]::Exists($out)) {
        [void][System.IO.Directory]::CreateDirectory($CacheDir)
        $tmp = $out + '.' + [System.Diagnostics.Process]::GetCurrentProcess().Id + '.tmp'
        [System.IO.File]::WriteAllText($tmp, $newText, (New-Object System.Text.UTF8Encoding($true)))   # UTF-8 with BOM (Windows PowerShell 5.1)
        Move-Item -LiteralPath $tmp -Destination $out -Force
    }
    return $out
}

function global:Invoke-KekenikProfileLoad {
    param([string[]]$__kkPaths, [string]$__kkCache)
    # Invoked as `. Invoke-KekenikProfileLoad …` so that everything a profile defines lands in the caller's (global) scope.
    $__kkEap = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    $global:__KekenikGuardReport = @()
    foreach ($__kkP in $__kkPaths) {
        if ((-not $__kkP) -or (-not (Test-Path -LiteralPath $__kkP -PathType Leaf))) { continue }
        $__kkFile = $__kkP
        try { $__kkFile = __kekenik_Sanitize -Path $__kkP -CacheDir $__kkCache } catch { $__kkFile = $__kkP }
        if ($__kkFile -ne $__kkP) { $global:__KekenikGuardReport += "sanitized: $__kkP" }
        try { . $__kkFile } catch { Write-Host "Profile error in ${__kkP}: $($_.Exception.Message)" -ForegroundColor Yellow }
    }
    $ErrorActionPreference = $__kkEap
    Remove-Variable -Name __kkPaths, __kkCache, __kkEap, __kkP, __kkFile -ErrorAction SilentlyContinue
}

if ($env:KEKENIK_LOAD_PROFILES -eq '1') {
    Remove-Item Env:\KEKENIK_LOAD_PROFILES -ErrorAction SilentlyContinue
    $__kkData = $env:KEKENIK_DATA_DIR
    if (-not $__kkData) { $__kkData = [System.IO.Path]::Combine([System.IO.Path]::GetTempPath(), 'KekenikData') }
    Remove-Item Env:\KEKENIK_DATA_DIR -ErrorAction SilentlyContinue
    $__kkList = @($PROFILE.AllUsersAllHosts, $PROFILE.AllUsersCurrentHost, $PROFILE.CurrentUserAllHosts, $PROFILE.CurrentUserCurrentHost)
    if ($env:KEKENIK_PROFILE_PATHS) {   # diagnostics / test hook: explicit profile list separated by '|'
        $__kkList = @($env:KEKENIK_PROFILE_PATHS.Split([char]'|'))
        Remove-Item Env:\KEKENIK_PROFILE_PATHS -ErrorAction SilentlyContinue
    }
    . Invoke-KekenikProfileLoad -__kkPaths $__kkList -__kkCache ([System.IO.Path]::Combine($__kkData, 'cache', 'profiles'))
    Remove-Variable -Name __kkData, __kkList -ErrorAction SilentlyContinue
}
Remove-Item Function:\Invoke-KekenikProfileLoad, Function:\__kekenik_Sanitize -ErrorAction SilentlyContinue

# Shell integration switched off in Settings: the profile loader above is all that was needed.
if ($env:KEKENIK_NO_OSC -eq '1') {
    Remove-Item Env:\KEKENIK_NO_OSC -ErrorAction SilentlyContinue
    return
}
$env:KEKENIK_SHELL_INTEGRATION = '1'

# The prompt wrapper is installed AFTER the profiles: whatever prompt they defined (oh-my-posh, starship, …) is wrapped.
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
    $seq += "$esc]133;A$bel"
    $loc = $executionContext.SessionState.Path.CurrentLocation
    # FileSystem provider only: Registry:\ / Cert:\ / Env:\ are not directories a new tab could start in
    $cwdSeq = ''
    if ($loc.Provider.Name -eq 'FileSystem') { $cwdSeq = "$esc]9;9;`"$($loc.ProviderPath)`"$esc\" }
    $global:LASTEXITCODE = $lastCode   # prompt frameworks (oh-my-posh) read the status of the command that just ran
    $inner = if ($global:__KekenikOrigPrompt) { & $global:__KekenikOrigPrompt } else { "PS $($loc.Path)> " }
    $global:LASTEXITCODE = $lastCode   # the wrapped prompt must not change what the user sees in $LASTEXITCODE
    # a prompt that already announces the directory (oh-my-posh does) is not announced twice
    if (([string]$inner).IndexOf("$esc]9;9;") -ge 0) { $cwdSeq = '' }
    $seq += $cwdSeq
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
