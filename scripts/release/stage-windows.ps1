# What the Windows installer carries besides the app: the Visual C++ runtime's own installer, and the config that puts it
# and the hooks (src-tauri/windows/hooks.nsh) inside. Prints that config's path:
#   bash scripts/release/signed.sh false KEYS bunx tauri build --bundles nsis --config "$(pwsh scripts/release/stage-windows.ps1 OUT)"
param([Parameter(Mandatory = $true)][string]$Out)
$ErrorActionPreference = "Stop"
$ProgressPreference = "SilentlyContinue"
# Microsoft's own address of this one version (what https://aka.ms/vs/17/release/vc_redist.x64.exe led to on 2026-12-24).
$Sha256 = "cc0ff0eb1dc3f5188ae6300faef32bf5beeba4bdd6e8e445a9184072096b713b"
$Url = "https://download.visualstudio.microsoft.com/download/pr/ced55bd0-7b56-4221-832d-ba87f2f40e8c/$($Sha256.ToUpper())/VC_redist.x64.exe"
$Root = (Resolve-Path "$PSScriptRoot/../..").Path
New-Item -ItemType Directory -Force $Out | Out-Null
$Out = (Resolve-Path $Out).Path
$Redist = Join-Path $Out "vc_redist.x64.exe"
Invoke-WebRequest -Uri $Url -OutFile $Redist
$Actual = (Get-FileHash $Redist -Algorithm SHA256).Hash.ToLower()
if ($Actual -ne $Sha256) { throw "stage-windows: vc_redist.x64.exe is $Actual, not $Sha256" }
$Config = Join-Path $Out "tauri.bundle-windows.conf.json"
$Text = (Get-Content -Raw "$Root/src-tauri/tauri.bundle-windows.conf.json.in").Replace("@REDIST@", $Redist.Replace("\", "/")).Replace("@HOOKS@", "$Root/src-tauri/windows/hooks.nsh".Replace("\", "/"))
[IO.File]::WriteAllText($Config, $Text)
Write-Output $Config
