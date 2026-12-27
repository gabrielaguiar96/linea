# Gives a CI machine something to play on: GitHub's Windows machines have no audio device, and so no mixer to talk to.
# It is Scream, an open source virtual sound card (MS-PL), at a pinned release; what it plays, nobody hears.
# It installs a driver and a certificate this machine then trusts: never on a person's.
# Usage: pwsh scripts/windows/audio-output.ps1
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true') { throw 'audio-output: only on a machine of the CI, for it installs a driver' }
$Url = 'https://github.com/duncanthrax/scream/releases/download/4.0/Scream4.0.zip'
$Sha256 = 'fa33e25f9a46c61e4e0cd83362c51c3d2a45c6fe4091aad7507e240e40f1a520'

$work = Join-Path $env:RUNNER_TEMP 'scream'
$zip = "$work.zip"
Invoke-WebRequest $Url -OutFile $zip -MaximumRetryCount 5 -RetryIntervalSec 5
if ((Get-FileHash $zip -Algorithm SHA256).Hash -ne $Sha256) { throw 'audio-output: not the pinned release' }
Expand-Archive $zip -DestinationPath $work
$driver = Join-Path $work 'Install\driver\x64'

# The signature it came with has expired: signed again, by a key made here and trusted here alone.
$cert = New-SelfSignedCertificate -Type CodeSigningCert -Subject 'CN=Linea CI audio output' -CertStoreLocation Cert:\LocalMachine\My
Export-Certificate -Cert $cert -FilePath "$work\ci.cer" | Out-Null
foreach ($store in 'Root', 'TrustedPublisher') { Import-Certificate -FilePath "$work\ci.cer" -CertStoreLocation "Cert:\LocalMachine\$store" | Out-Null }
$signtool = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\*\x64\signtool.exe" | Sort-Object FullName | Select-Object -Last 1
& $signtool.FullName sign /fd SHA256 /sm /sha1 $cert.Thumbprint "$driver\scream.cat"
if ($LASTEXITCODE) { throw "audio-output: signtool ended with $LASTEXITCODE" }
& "$work\Install\helpers\devcon-x64.exe" install "$driver\Scream.inf" '*Scream'
if ($LASTEXITCODE) { throw "audio-output: devcon ended with $LASTEXITCODE" }

Start-Service audiosrv
# Windows lists it a moment after the driver is in.
$deadline = (Get-Date).AddSeconds(60)
while (-not ($output = Get-PnpDevice -Class AudioEndpoint -PresentOnly -Status OK -ErrorAction SilentlyContinue)) {
  if ((Get-Date) -gt $deadline) { throw 'audio-output: the driver is in, and Windows lists nothing to play on' }
  Start-Sleep -Milliseconds 500
}
"audio-output: $($output.FriendlyName -join ', ')"
