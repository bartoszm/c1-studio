<#
.SYNOPSIS
  Packs a built c1studio.exe into an MSIX for the Microsoft Store.

.DESCRIPTION
  The Store signs the package itself, so the default output is unsigned and only good for
  uploading to Partner Center. With -DevCert the package is signed with a self-signed
  certificate whose subject is the manifest's publisher, so it can be installed on this
  machine for testing (trust the .cer once, see the message at the end).

  Build the exe first:  cd app; pnpm tauri build --no-bundle

.PARAMETER Exe
  The app to pack. Default: <target dir>\release\c1studio.exe, the target dir being
  $env:CARGO_TARGET_DIR or the repo's target\.

.PARAMETER OutDir
  Where the .msix (and with -DevCert the .pfx and .cer) go. Default: <repo>\target\msix.

.EXAMPLE
  ./scripts/pack-msix.ps1 -DevCert
#>
[CmdletBinding()]
param(
  [string]$Exe,
  [string]$OutDir,
  [switch]$DevCert
)

$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent $PSScriptRoot
$msixSrc = Join-Path $repo 'app\src-tauri\windows\msix'
$icons = Join-Path $repo 'app\src-tauri\icons'

if (-not $Exe) {
  $target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $repo 'target' }
  $Exe = Join-Path $target 'release\c1studio.exe'
}
if (-not (Test-Path $Exe)) { throw "no app at ${Exe}: build it with 'pnpm tauri build --no-bundle' in app\" }
if (-not $OutDir) { $OutDir = Join-Path $repo 'target\msix' }

# The Store wants four parts with the last one 0.
$version = (Get-Content (Join-Path $repo 'app\src-tauri\tauri.conf.json') -Raw | ConvertFrom-Json).version
if ($version -notmatch '^\d+\.\d+\.\d+$') { throw "tauri.conf.json version '$version' is not X.Y.Z" }
$msixVersion = "$version.0"

$identity = Get-Content (Join-Path $msixSrc 'identity.json') -Raw | ConvertFrom-Json

# The newest Windows SDK's tools.
function Find-SdkTool([string]$name) {
  $bin = 'C:\Program Files (x86)\Windows Kits\10\bin'
  $found = Get-ChildItem $bin -Directory -ErrorAction SilentlyContinue |
    Where-Object { $_.Name -match '^\d+\.\d+\.\d+\.\d+$' } |
    Sort-Object { [version]$_.Name } -Descending |
    ForEach-Object { Join-Path $_.FullName "x64\$name" } |
    Where-Object { Test-Path $_ } |
    Select-Object -First 1
  if (-not $found) { throw "$name not found: install the Windows SDK" }
  $found
}
$makeappx = Find-SdkTool 'makeappx.exe'

# Stage: the exe, the filled-in manifest and the logos.
$stage = Join-Path $OutDir 'stage'
if (Test-Path $stage) { Remove-Item -Recurse -Force $stage }
New-Item -ItemType Directory -Force (Join-Path $stage 'Assets') | Out-Null
Copy-Item $Exe (Join-Path $stage 'c1studio.exe')
foreach ($logo in 'StoreLogo.png', 'Square44x44Logo.png', 'Square71x71Logo.png', 'Square150x150Logo.png') {
  Copy-Item (Join-Path $icons $logo) (Join-Path $stage "Assets\$logo")
}
$esc = { param($s) [System.Security.SecurityElement]::Escape($s) }
$manifest = (Get-Content (Join-Path $msixSrc 'Package.appxmanifest') -Raw).
  Replace('{{IDENTITY_NAME}}', (& $esc $identity.name)).
  Replace('{{PUBLISHER}}', (& $esc $identity.publisher)).
  Replace('{{PUBLISHER_DISPLAY_NAME}}', (& $esc $identity.publisherDisplayName)).
  Replace('{{VERSION}}', $msixVersion)
if ($manifest -match '\{\{') { throw 'Package.appxmanifest has a placeholder this script does not fill' }
[System.IO.File]::WriteAllText((Join-Path $stage 'AppxManifest.xml'), $manifest, [System.Text.UTF8Encoding]::new($false))

$msix = Join-Path $OutDir "C1.Studio_${version}_x64.msix"
& $makeappx pack /o /h SHA256 /d $stage /p $msix | Out-Host
if ($LASTEXITCODE -ne 0) { throw "makeappx failed ($LASTEXITCODE)" }

if ($DevCert) {
  $signtool = Find-SdkTool 'signtool.exe'
  $pfx = Join-Path $OutDir 'devcert.pfx'
  $cer = Join-Path $OutDir 'devcert.cer'
  # Not a secret: the certificate only signs local test packages.
  $password = ConvertTo-SecureString 'c1studio-dev' -AsPlainText -Force
  $cert = Get-ChildItem Cert:\CurrentUser\My -CodeSigningCert |
    Where-Object { $_.Subject -eq $identity.publisher -and $_.NotAfter -gt (Get-Date) } |
    Select-Object -First 1
  if (-not $cert) {
    $cert = New-SelfSignedCertificate -Type CodeSigningCert -Subject $identity.publisher `
      -CertStoreLocation Cert:\CurrentUser\My -KeyUsage DigitalSignature `
      -TextExtension @('2.5.29.37={text}1.3.6.1.5.5.7.3.3', '2.5.29.19={text}')
  }
  Export-PfxCertificate -Cert $cert -FilePath $pfx -Password $password | Out-Null
  Export-Certificate -Cert $cert -FilePath $cer | Out-Null
  & $signtool sign /fd SHA256 /f $pfx /p 'c1studio-dev' $msix | Out-Host
  if ($LASTEXITCODE -ne 0) { throw "signtool failed ($LASTEXITCODE)" }
  Write-Host ''
  Write-Host "Signed with a dev certificate ($($identity.publisher)). To install, trust it once (as administrator):"
  Write-Host "  Import-Certificate -FilePath '$cer' -CertStoreLocation Cert:\LocalMachine\TrustedPeople"
  Write-Host "then:  Add-AppxPackage '$msix'"
} else {
  Write-Host "Unsigned, for upload to Partner Center (the Store signs it): $msix"
}
