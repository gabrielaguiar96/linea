# What the Windows installer must do, on a machine that has the Visual C++ runtime (a CI machine: it installs and removes
# Linea for the current user). Installs in silence, looks at what is there, starts it twice, installs over it, uninstalls.
param([Parameter(Mandatory = $true)][string]$Installer)
$ErrorActionPreference = "Stop"
function Fail($why) { throw "verify-windows: $why" }
$Installer = (Resolve-Path $Installer).Path
$Root = (Resolve-Path "$PSScriptRoot/../..").Path
$Dir = Join-Path $env:LOCALAPPDATA "Linea"
$Exe = Join-Path $Dir "linea.exe"
$Cache = Join-Path $env:LOCALAPPDATA "linea\Linea\cache"
$Config = Join-Path $env:APPDATA "linea\Linea\config"
if (Test-Path $Exe) { Fail "Linea is installed here already" }
function Install { $p = Start-Process $Installer -ArgumentList "/S" -PassThru -Wait; if ($p.ExitCode -ne 0) { Fail "the installer ended with $($p.ExitCode)" } }
# The uninstaller copies itself away and goes on from there: the wait is for what it takes.
function Uninstall($more) {
  Start-Process (Join-Path $Dir "uninstall.exe") -ArgumentList (@("/S") + $more) -Wait
  foreach ($i in 1..60) { if (-not (Test-Path $Exe) -and -not (Test-Path (Join-Path $Dir "uninstall.exe"))) { Start-Sleep 2; return }; Start-Sleep -Milliseconds 500 }
  Fail "uninstalled, and still there"
}
function Leave-Data { foreach ($d in $Cache, $Config) { New-Item -ItemType Directory -Force $d | Out-Null; Set-Content (Join-Path $d "verify.txt") "data" } }

Install
if (-not (Test-Path $Exe)) { Fail "no linea.exe in $Dir" }
if (Test-Path (Join-Path $Dir "vc_redist.x64.exe")) { Fail "vc_redist.x64.exe was left behind" }
foreach ($notice in "LICENSE", "THIRD_PARTY.md") { if (-not (Test-Path (Join-Path $Dir $notice))) { Fail "no $notice" } }
& bash "$Root/scripts/release/guard.sh".Replace("\", "/") $Exe.Replace("\", "/")
if ($LASTEXITCODE -ne 0) { Fail "the guard refuses linea.exe" }

# Every DLL of the Visual C++ runtime that linea.exe imports is one the hook looks for.
$vswhere = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
$dumpbin = & $vswhere -latest -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -find "VC\Tools\MSVC\**\bin\Hostx64\x64\dumpbin.exe" | Select-Object -First 1
if (-not $dumpbin) { Fail "no dumpbin.exe" }
$imports = & $dumpbin /nologo /dependents $Exe | ForEach-Object { $_.Trim() } | Where-Object { $_ -match '^(MSVCP|VCRUNTIME|VCOMP|CONCRT)\S*\.dll$' }
$hook = Get-Content -Raw "$Root/src-tauri/windows/hooks.nsh"
foreach ($dll in $imports) { if ($hook -notmatch [regex]::Escape("`$SYSDIR\$dll")) { Fail "linea.exe imports $dll, which the hook does not look for" } }

# A second start shows the first one and ends. Neither reaches YouTube: the workflow closes its names in the hosts file.
$log = Join-Path $env:TEMP "linea-first.txt"
$first = Start-Process $Exe -PassThru -RedirectStandardError $log
Start-Sleep 15
if ($first.HasExited) { Fail "linea.exe ended by itself with $($first.ExitCode): $(Get-Content -Raw $log)" }
# (Out of the way first, as a person who opens it again has it.)
Add-Type -Namespace Win -Name User -MemberDefinition @"
[DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr window, int how);
[DllImport("user32.dll")] public static extern bool IsIconic(IntPtr window);
[DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
"@
$first.Refresh()
$window = $first.MainWindowHandle
if ($window -eq [IntPtr]::Zero) { Fail "the first start has no window" }
[Win.User]::ShowWindow($window, 6) | Out-Null # SW_MINIMIZE
Start-Sleep 1
if (-not [Win.User]::IsIconic($window)) { Fail "the window did not minimize" }
$second = Start-Process $Exe -PassThru
if (-not $second.WaitForExit(15000)) { Fail "a second start stays open" }
if (@(Get-Process linea).Count -ne 1) { Fail "not one Linea after two starts" }
Start-Sleep 2
if ([Win.User]::IsIconic($window)) { Fail "a second start left the first one's window minimized" }
if ([Win.User]::GetForegroundWindow() -ne $window) { Fail "a second start did not bring the first one's window to the front" }
$said = Get-Content -Raw $log
Write-Output $said
if ($said -notmatch "first screen decided") { Fail "it never decided its first screen" }
if ($said -match " ERROR |panicked") { Fail "its log has an error" }
Stop-Process -Id $first.Id
$first.WaitForExit()

Leave-Data
Install # over the one there, as an update is
foreach ($d in $Cache, $Config) { if (-not (Test-Path (Join-Path $d "verify.txt"))) { Fail "an install over it took the data in $d" } }
Uninstall @()
foreach ($d in $Cache, $Config) { if (-not (Test-Path (Join-Path $d "verify.txt"))) { Fail "a plain uninstall took the data in $d" } }
Install
$beside = Join-Path $env:APPDATA "linea-verify-beside"
New-Item -ItemType Directory -Force $beside | Out-Null
Uninstall @("/DELETEAPPDATA")
foreach ($d in $Cache, $Config) { if (Test-Path $d) { Fail "asked to take the data, it left $d" } }
if (-not (Test-Path $beside)) { Fail "it took a folder that is not Linea's" }
Remove-Item $beside
Write-Output "installer: $((Get-Item $Installer).Length) bytes"
Write-Output "verify-windows: ok"
