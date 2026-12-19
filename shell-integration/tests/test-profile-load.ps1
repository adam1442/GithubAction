# Test matrix for the profile loader in kekenik.ps1 (PowerShell 7 on Linux/Windows; the script under test itself is 5.1-safe).
#   DOTNET_SYSTEM_GLOBALIZATION_INVARIANT=1 pwsh -NoProfile -File shell-integration/tests/test-profile-load.ps1
# Every case starts a REAL child shell with the production launch shape (-NoLogo -NoProfile -NoExit -Command ". ([scriptblock]::Create(...))"),
# stdin closed, 20 s timeout; any "Supply values" prompt in the output is a failure.
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)
$ps1 = Join-Path $root 'kekenik.ps1'
$pwshExe = (Get-Process -Id $PID).Path
$work = Join-Path ([IO.Path]::GetTempPath()) ('kk-test-' + [guid]::NewGuid().ToString('N'))
$mods = Join-Path $work 'modules'
foreach ($m in @(@('Foo', 'FOO_LOADED'), @('Bar', 'BAR_LOADED'), @('Microsoft.WinGet.CommandNotFound', 'WINGET_LOADED'))) {
    $d = Join-Path $mods $m[0]
    [void][IO.Directory]::CreateDirectory($d)
    [IO.File]::WriteAllText((Join-Path $d ($m[0] + '.psm1')), "`$global:$($m[1]) = 1`n")
}
$utf8 = New-Object System.Text.UTF8Encoding($false)
$failures = 0
function Check([string]$name, [bool]$ok, [string]$detail) {
    if ($ok) { Write-Host "  ok    $name" -ForegroundColor Green }
    else { Write-Host "  FAIL  $name`n        $detail" -ForegroundColor Red; $script:failures++ }
}
$probe = @'
$o = 'PROBE|winget={0}|foo={1}|bar={2}|myfunc={3}|myalias={4}|myvar={5}|seen={6}|report={7}|persian={8}|impfn={9}' -f `
  [bool]$global:WINGET_LOADED, [bool]$global:FOO_LOADED, [bool]$global:BAR_LOADED, `
  [bool](Get-Command MyFunc -CommandType Function -ErrorAction SilentlyContinue), [bool](Get-Alias myal -ErrorAction SilentlyContinue), `
  $global:MyVar, $global:SEEN, (@($global:__KekenikGuardReport).Count), `
  ((@(([string]$global:PERSIAN).ToCharArray() | ForEach-Object { [int]$_ })) -join ','), `
  [bool](Get-Command Import-Module -CommandType Function -ErrorAction SilentlyContinue)
Write-Output $o
$pr = prompt
Write-Output ('PROMPT|' + ($pr -replace [char]27, '<ESC>' -replace [char]7, '<BEL>'))
Write-Output ('LEFTOVER|' + [bool](Get-Command Invoke-KekenikProfileLoad, __kekenik_Sanitize -ErrorAction SilentlyContinue))
'@ -replace "`r?`n", '; ' -replace '`; ', ''

function Run-Case([string[]]$profiles, [string]$extra = '') {
    $data = Join-Path $work ('data-' + [guid]::NewGuid().ToString('N'))
    $paths = @()
    $i = 0
    foreach ($p in $profiles) {
        $f = Join-Path $work ('profile-' + [guid]::NewGuid().ToString('N') + '.ps1')
        [IO.File]::WriteAllText($f, $p, $utf8)
        $paths += $f
        $i++
    }
    $psi = New-Object System.Diagnostics.ProcessStartInfo
    $psi.FileName = $pwshExe
    foreach ($a in @('-NoLogo', '-NoProfile', '-NoExit', '-Command', (". ([scriptblock]::Create([IO.File]::ReadAllText('" + $ps1.Replace("'", "''") + "')))" + $extra + '; ' + $probe))) { [void]$psi.ArgumentList.Add($a) }
    $psi.RedirectStandardInput = $true; $psi.RedirectStandardOutput = $true; $psi.RedirectStandardError = $true
    $psi.UseShellExecute = $false
    $psi.StandardOutputEncoding = [Text.Encoding]::UTF8
    $psi.Environment['KEKENIK_LOAD_PROFILES'] = '1'
    $psi.Environment['KEKENIK_DATA_DIR'] = $data
    $psi.Environment['KEKENIK_PROFILE_PATHS'] = ($paths + @((Join-Path $work 'does-not-exist.ps1'))) -join '|'
    $psi.Environment['PSModulePath'] = $mods + [IO.Path]::PathSeparator + $env:PSModulePath
    $proc = [System.Diagnostics.Process]::Start($psi)
    $proc.StandardInput.Close()
    $so = $proc.StandardOutput.ReadToEndAsync(); $se = $proc.StandardError.ReadToEndAsync()
    $timedOut = -not $proc.WaitForExit(20000)
    if ($timedOut) { $proc.Kill() } else { [void]$so.Wait(5000) }
    $out = $so.Result + "`n" + $se.Result
    return [pscustomobject]@{ Out = $out; TimedOut = $timedOut; Data = $data; Paths = $paths }
}
function Field($r, [string]$k) { if ($r.Out -match ('\|' + $k + '=([^|\r\n]*)')) { return $Matches[1] } return $null }
function Base($name, $r) {
    Check "${name}: finished (no hang)" (-not $r.TimedOut) 'timed out after 20 s'
    Check "${name}: no interactive prompt" ($r.Out -notmatch 'Supply values|Name\[0\]') $r.Out
    Check "${name}: no Import-Module proxy" ((Field $r 'impfn') -eq 'False') (Field $r 'impfn')
    Check "${name}: loader helpers removed" ($r.Out -match 'LEFTOVER\|False') $r.Out
}

$wg = 'Import-Module -Name Microsoft.WinGet.CommandNotFound'
Write-Host 'plain Import-Module line'
$r = Run-Case @("`$global:SEEN = 'x'`n$wg`n`$global:MyVar = 'after'`n")
Base 'plain' $r
Check 'plain: WinGet module NOT imported' ((Field $r 'winget') -eq 'False') $r.Out
Check 'plain: rest of the profile ran' ((Field $r 'myvar') -eq 'after') $r.Out
Check 'plain: sanitized copy used' ((Field $r 'report') -eq '1') $r.Out
$cache = @(Get-ChildItem (Join-Path $r.Data 'cache/profiles') -Filter *.ps1)
Check 'plain: copy has UTF-8 BOM' (($cache.Count -eq 1) -and ([IO.File]::ReadAllBytes($cache[0].FullName)[0] -eq 0xEF)) ('' + $cache.Count)

Write-Host 'PowerToys block'
$pt = "#f45873b3-b655-43a6-b217-97c00aa0db58 PowerToys CommandNotFound module`n`nImport-Module -Name Microsoft.WinGet.CommandNotFound`n#f45873b3-b655-43a6-b217-97c00aa0db58`n`$global:MyVar = 'pt'`n"
$r = Run-Case @($pt); Base 'powertoys' $r
Check 'powertoys: WinGet NOT imported, profile continues' (((Field $r 'winget') -eq 'False') -and ((Field $r 'myvar') -eq 'pt')) $r.Out

Write-Host 'statement variants'
$variants = @(
    'Import-Module Microsoft.WinGet.CommandNotFound',
    'ipmo Microsoft.WinGet.CommandNotFound',
    'Import-Module -Name Microsoft.WinGet.CommandNotFound -ErrorAction SilentlyContinue',
    'try { Import-Module -Name Microsoft.WinGet.CommandNotFound -ErrorAction Stop } catch { Write-Host oops }',
    'if ($true) { Import-Module "Microsoft.WinGet.CommandNotFound" }',
    'Microsoft.PowerShell.Core\Import-Module Microsoft.WinGet.CommandNotFound',
    'Get-Module -ListAvailable Microsoft.WinGet.CommandNotFound | Import-Module',
    'Import-Module Foo, Microsoft.WinGet.CommandNotFound'
)
foreach ($v in $variants) {
    $r = Run-Case @("$v`n`$global:MyVar = 'ok'`n")
    Base $v $r
    Check "$v : WinGet NOT imported, profile continues" (((Field $r 'winget') -eq 'False') -and ((Field $r 'myvar') -eq 'ok')) $r.Out
}
$r = Run-Case @("Import-Module Foo, Microsoft.WinGet.CommandNotFound`n")
Check 'array form: the other module still loads' ((Field $r 'foo') -eq 'True') $r.Out

Write-Host 'other Import-Module forms behave as without Kekenik'
$mixed = "$wg`nGet-Module -ListAvailable Foo | Import-Module`n`$names = @('Bar')`nImport-Module -Name `$names`n`$p = @{ Name = 'Foo' }`nImport-Module @p`nImport-Module Foo,Bar`n`$global:MyVar = 'mixed'`n"
$r = Run-Case @($mixed); Base 'mixed' $r
Check 'mixed: Foo+Bar loaded, WinGet not' (((Field $r 'foo') -eq 'True') -and ((Field $r 'bar') -eq 'True') -and ((Field $r 'winget') -eq 'False') -and ((Field $r 'myvar') -eq 'mixed')) $r.Out
Check 'mixed: no errors printed' ($r.Out -notmatch 'Cannot bind|not loaded|Error') $r.Out

Write-Host 'global scope + prompt wrapper'
$scope = "$wg`nfunction MyFunc { 'hi' }`nSet-Alias myal Get-Date`n`$MyVar = 'scoped'`nfunction prompt { 'CUSTOM> ' }`n"
$r = Run-Case @($scope); Base 'scope' $r
Check 'scope: function/alias/variable visible afterwards' (((Field $r 'myfunc') -eq 'True') -and ((Field $r 'myalias') -eq 'True') -and ((Field $r 'myvar') -eq 'scoped')) $r.Out
Check 'scope: wrapper emits 133;A then OSC 9;9 path with ST' ($r.Out -match 'PROMPT\|<ESC>\]133;A<BEL><ESC>\]9;9;"[^"]+"<ESC>\\CUSTOM> <ESC>\]133;B<BEL>') $r.Out

Write-Host 'oh-my-posh style prompt'
$omp = @'
function prompt {
    $rc = $global:LASTEXITCODE
    $esc = [char]27
    "$esc]9;9;`"$($PWD.ProviderPath)`"$esc\" + "$esc[38;2;1;2;3mLEFT$esc[0m" + (' ' * 3) + "$esc[1000C$esc[10DRIGHT" + " code=$rc "
}
'@
$r = Run-Case @("$wg`n$omp"); Base 'omp' $r
$pl = ($r.Out -split "`n" | Where-Object { $_ -like 'PROMPT|*' } | Select-Object -First 1)
Check 'omp: one A, one B, one 9;9, prompt once, right segment intact' (($pl -match 'LEFT.*<ESC>\[1000C<ESC>\[10DRIGHT code=0 <ESC>\]133;B<BEL>$') -and (([regex]::Matches($pl, '133;A')).Count -eq 1) -and (([regex]::Matches($pl, '133;B')).Count -eq 1) -and (([regex]::Matches($pl, '\]9;9;')).Count -eq 1) -and (([regex]::Matches($pl, 'LEFT')).Count -eq 1)) $pl

Write-Host 'syntax errors'
$r = Run-Case @("if ( {`n"); Base 'syntax' $r
Check 'syntax: single warning, shell continues' (($r.Out -match 'Profile error in .*profile-') -and ($r.Out -match 'PROBE\|')) $r.Out
$r = Run-Case @("if ( {`n$wg`n"); Base 'syntax+winget' $r
Check 'syntax+winget: line fallback keeps WinGet out, shell continues' (((Field $r 'winget') -eq 'False') -and ($r.Out -match 'PROBE\|')) $r.Out

Write-Host 'non-ASCII round trip'
$fa = "$wg`n`$global:PERSIAN = '$([string]::new([char[]]@(0x633, 0x644, 0x627, 0x645)))'`n"
$r = Run-Case @($fa); Base 'persian' $r
Check 'persian: text survives the sanitized copy' ((Field $r 'persian') -eq '1587,1604,1575,1605') $r.Out

Write-Host 'profile without the module'
$r = Run-Case @("`$global:SEEN = `$PSCommandPath`n`$global:PERSIAN = 'a'`n"); Base 'clean' $r
Check 'clean: loaded from its ORIGINAL path, no sanitized copy' (((Field $r 'seen') -eq $r.Paths[0]) -and ((Field $r 'report') -eq '0')) $r.Out

Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
if ($failures -gt 0) { Write-Host "`n$failures check(s) failed" -ForegroundColor Red; exit 1 }
Write-Host "`nall checks passed" -ForegroundColor Green
