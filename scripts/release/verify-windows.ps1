# What the Windows installer must do, on a machine that has the Visual C++ runtime (a CI machine: it installs and removes
# Linea for the current user). Installs in silence, looks at what is there, updates it with no OpenMP, starts it twice, installs over it, uninstalls.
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

# linea.exe loads no DLL of the Visual C++ runtime as it opens, which it must do on a machine whose owner said no to it. What it
# loads later is what the hook looks for.
$vswhere = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
$dumpbin = & $vswhere -latest -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -find "VC\Tools\MSVC\**\bin\Hostx64\x64\dumpbin.exe" | Select-Object -First 1
if (-not $dumpbin) { Fail "no dumpbin.exe" }
$opening, $later = ((& $dumpbin /nologo /dependents $Exe) -join "`n") -split "delay load dependencies:", 2
if ($opening -notmatch "KERNEL32\.dll" -or -not $later) { Fail "dumpbin no longer says what linea.exe imports: $opening $later" }
function Redist($text) { [regex]::Matches($text, '(?im)^\s*((MSVCP|VCRUNTIME|VCOMP|CONCRT)\S*\.dll)\s*$') | ForEach-Object { $_.Groups[1].Value } }
if (Redist $opening) { Fail "linea.exe does not open without $(Redist $opening)" }
if ((Redist $later) -notcontains "VCOMP140.dll") { Fail "linea.exe loads no VCOMP140.dll later: $later" }
$hook = Get-Content -Raw "$Root/src-tauri/windows/hooks.nsh"
foreach ($dll in Redist $later) { if ($hook -notmatch [regex]::Escape("`$SYSDIR\$dll")) { Fail "linea.exe imports $dll, which the hook does not look for" } }

# And it does open without them: for the starts below this machine has no OpenMP.
$Omp = Join-Path $env:SystemRoot "System32\VCOMP140.dll"
& takeown /f $Omp | Out-Null
& icacls $Omp /grant "*S-1-5-32-544:F" | Out-Null
Rename-Item $Omp "VCOMP140.away"
if (Test-Path $Omp) { Fail "VCOMP140.dll is still there" }

# Nor does a new version that comes by itself bring them: it does not ask for the administrator (hooks.nsh). As the updater runs it.
$update = Start-Process $Installer -ArgumentList "/P", "/UPDATE" -PassThru
if (-not $update.WaitForExit(120000)) { Fail "the update waits for a hand" }
if ($update.ExitCode -ne 0) { Fail "the update ended with $($update.ExitCode)" }
if (Test-Path $Omp) { Fail "the update installed the Visual C++ runtime" }
if (Test-Path (Join-Path $Dir "vc_redist.x64.exe")) { Fail "the update left vc_redist.x64.exe behind" }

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
Rename-Item (Join-Path $env:SystemRoot "System32\VCOMP140.away") "VCOMP140.dll"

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
