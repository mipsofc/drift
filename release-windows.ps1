param()
$ErrorActionPreference='Stop'
Set-Location -LiteralPath $PSScriptRoot
$cfg=Get-Content -Raw -LiteralPath 'src-tauri\tauri.conf.json' | ConvertFrom-Json
$version=[string]$cfg.version
if($version -notmatch '^\d+\.\d+\.\d+$'){throw 'Set a stable semantic version in the Drift Tauri config first.'}
$tag="v$version"
$previousKey=$env:TAURI_SIGNING_PRIVATE_KEY
$previousPass=$env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD
try {
 if(!$previousKey){
  $keys=Join-Path $env:LOCALAPPDATA 'DriftSigning'
  $key=Join-Path $keys 'drift-update.key'
  $secret=Join-Path $keys 'password.dpapi'
  if(!(Test-Path -LiteralPath $key) -or !(Test-Path -LiteralPath $secret)){
   throw 'Provide the existing release signing key through the environment or the local DriftSigning files.'
  }
  $pub=(Get-Content -LiteralPath "$key.pub" -Raw).Trim()
  if(!$pub -or $cfg.plugins.updater.pubkey -cne $pub){throw 'The release public key does not match the local signing key.'}
  $secure=Get-Content -LiteralPath $secret -Raw | ConvertTo-SecureString
  $env:TAURI_SIGNING_PRIVATE_KEY=$key
  $env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD=[System.Net.NetworkCredential]::new('', $secure).Password
 }
 npm.cmd run tauri -- build --bundles nsis --target x86_64-pc-windows-msvc --config src-tauri/tauri.release.conf.json
 if($LASTEXITCODE -ne 0){throw 'Signed installer build failed'}
}finally{
 $env:TAURI_SIGNING_PRIVATE_KEY=$previousKey
 $env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD=$previousPass
}
$name="Drift_${version}_x64-setup.exe"
$installer=Join-Path $PSScriptRoot "src-tauri\target\x86_64-pc-windows-msvc\release\bundle\nsis\$name"
$sig=(Get-Content -LiteralPath "$installer.sig" -Raw).Trim()
if(!$sig){throw 'Updater signature is missing'}
[void][Convert]::FromBase64String($sig)
$out=Join-Path $PSScriptRoot "releases\$tag"
New-Item -Path $out -ItemType Directory -Force | Out-Null
Copy-Item -LiteralPath $installer -Destination $out -Force
Copy-Item -LiteralPath "$installer.sig" -Destination $out -Force
$platform=[ordered]@{url="https://github.com/flereofc/drift/releases/download/$tag/$name";signature=$sig}
$manifest=[ordered]@{version=$version;platforms=[ordered]@{'windows-x86_64'=$platform}}
[IO.File]::WriteAllText((Join-Path $out 'latest.json'),($manifest | ConvertTo-Json -Depth 5))
if((Get-FileHash -LiteralPath $installer).Hash -ne (Get-FileHash -LiteralPath (Join-Path $out $name)).Hash){throw 'Installer copy could not be verified'}
Write-Output "Release files ready at $out"
