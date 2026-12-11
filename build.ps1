param([switch]$Offline)
$ErrorActionPreference='Stop'
Push-Location $PSScriptRoot
try {
 if(!(Test-Path -LiteralPath 'node_modules\.bin\vite.cmd')) {
  if($Offline){npm.cmd ci --offline --no-audit --no-fund}else{npm.cmd ci --no-audit --no-fund}
  if($LASTEXITCODE -ne 0){exit $LASTEXITCODE}
 }
 npm.cmd run build
 if($LASTEXITCODE -ne 0){exit $LASTEXITCODE}
 $argsList=@('build','--release','--locked','--features','custom-protocol','--manifest-path','src-tauri\Cargo.toml')
 if($Offline){$argsList+='--offline'}
 & cargo @argsList
 if($LASTEXITCODE -ne 0){exit $LASTEXITCODE}
 # Unbundled builds find the built-in extension next to the exe (bundled
 # installs resolve it through the resource dir instead).
 New-Item -ItemType Directory -Force 'src-tauri\target\release\extensions' | Out-Null
 Copy-Item -LiteralPath 'src-tauri\extensions\ublock-origin-lite.crx' -Destination 'src-tauri\target\release\extensions\ublock-origin-lite.crx' -Force
} finally {Pop-Location}