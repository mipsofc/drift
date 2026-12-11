param([Parameter(Mandatory=$true)][string]$AppImage)
$ErrorActionPreference='Stop'
Set-Location -LiteralPath $PSScriptRoot
$cfg=Get-Content -Raw -LiteralPath 'src-tauri\tauri.conf.json' | ConvertFrom-Json
$version=[string]$cfg.version
if($version -notmatch '^\d+\.\d+\.\d+$'){throw 'Invalid version'}
$name="Drift_${version}_amd64.AppImage"
$source=(Resolve-Path -LiteralPath $AppImage).Path
if((Split-Path -Leaf $source) -cne $name){throw "Expected $name"}
$out=Join-Path $PSScriptRoot "releases\v$version"
$manifestPath=Join-Path $out 'latest.json'
$manifest=Get-Content -Raw -LiteralPath $manifestPath | ConvertFrom-Json
if($manifest.version -cne $version -or !$manifest.platforms.'windows-x86_64'){throw 'Expected matching signed Windows release manifest'}
$dest=Join-Path $out $name
if((Test-Path -LiteralPath $dest) -or (Test-Path -LiteralPath "$dest.sig") -or $manifest.platforms.'linux-x86_64'){throw 'Linux release already staged; refusing to overwrite'}
$keys=Join-Path $env:LOCALAPPDATA 'DriftSigning'
$key=Join-Path $keys 'drift-update.key'
$secret=Join-Path $keys 'password.dpapi'
$pub=(Get-Content -LiteralPath "$key.pub" -Raw).Trim()
if(!$pub -or $cfg.plugins.updater.pubkey -cne $pub){throw 'Unexpected Drift public key'}
$secure=Get-Content -LiteralPath $secret -Raw | ConvertTo-SecureString
$priorKey=$env:TAURI_SIGNING_PRIVATE_KEY
$priorPass=$env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD
try{
  $env:TAURI_SIGNING_PRIVATE_KEY=$key
  $env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD=[System.Net.NetworkCredential]::new('', $secure).Password
  npm.cmd run tauri -- signer sign --app-version $version $source | Out-Null
  if($LASTEXITCODE){throw 'AppImage signing failed'}
}finally{
  $env:TAURI_SIGNING_PRIVATE_KEY=$priorKey
  $env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD=$priorPass
}
$sig=(Get-Content -LiteralPath "$source.sig" -Raw).Trim()
$test=Join-Path ([IO.Path]::GetTempPath()) ([Guid]::NewGuid().ToString('N')+'.drift-verify')
New-Item -Path $test -ItemType Directory | Out-Null
try{
  $pubPath=Join-Path $test 'public'
  $sigPath=Join-Path $test 'signature'
  [IO.File]::WriteAllBytes($pubPath,[Convert]::FromBase64String($pub))
  [IO.File]::WriteAllBytes($sigPath,[Convert]::FromBase64String($sig))
  $verify=Join-Path $PSScriptRoot 'src-tauri\target\verify_drift_local.exe'
  & $verify $pubPath $sigPath $source $version
  if($LASTEXITCODE){throw 'AppImage signature did not verify'}
}finally{
  Remove-Item -LiteralPath (Join-Path $test 'public'),(Join-Path $test 'signature') -ErrorAction SilentlyContinue
  Remove-Item -LiteralPath $test -ErrorAction SilentlyContinue
}
Copy-Item -LiteralPath $source -Destination $dest
if((Get-FileHash -LiteralPath $source).Hash -cne (Get-FileHash -LiteralPath $dest).Hash){throw 'Release copy did not verify'}
Copy-Item -LiteralPath "$source.sig" -Destination "$dest.sig"
$manifest.platforms | Add-Member -NotePropertyName 'linux-x86_64' -NotePropertyValue ([ordered]@{url="https://github.com/mipsofc/drift/releases/download/v$version/$name";signature=$sig})
$next=Join-Path $out 'latest.json.next'
[IO.File]::WriteAllText($next,($manifest | ConvertTo-Json -Depth 8))
[IO.File]::Replace($next,$manifestPath,$null)
"Signed AppImage and merged update manifest staged in $out"