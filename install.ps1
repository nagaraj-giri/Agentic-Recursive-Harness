# Build Musaid AI (ARH) in release mode and install it as a desktop app for this user.
# Start menu + desktop shortcuts with the product icon. Uninstall: delete %LOCALAPPDATA%\Musaid AI and the two shortcuts.
# (An NSIS installer needs a GitHub download that the company network blocks; this needs nothing extra.)
param([switch]$NoBuild, [switch]$Cdp)
$ErrorActionPreference = 'Continue'
$root = $PSScriptRoot
$gcc = Get-ChildItem "$env:LOCALAPPDATA\Temp\WinGet", "$root\..\toolchain" -Recurse -Filter gcc.exe -ErrorAction SilentlyContinue | Select-Object -First 1
$env:PATH = "$($gcc.DirectoryName);$root\..\node-v26.5.0-win-x64;$env:USERPROFILE\.cargo\bin;$env:PATH"
if (-not $NoBuild) {
  Push-Location "$root\ui-react"; npm.cmd run build; $ui = $LASTEXITCODE; Pop-Location
  if ($ui) { throw 'UI build failed' }
  Push-Location $root; npx.cmd --yes @tauri-apps/cli@2 build --no-bundle; $code = $LASTEXITCODE; Pop-Location
  if ($code) { throw 'release build failed' }
}
$releaseDir = "$root\src-tauri\target\release"
$src = "$releaseDir\arh.exe"
if (-not (Test-Path $src)) { throw "missing $src" }
$dir = "$env:LOCALAPPDATA\Musaid AI"
New-Item -ItemType Directory -Force $dir | Out-Null
Get-Process 'Musaid AI' -ErrorAction SilentlyContinue | Stop-Process -Force; Start-Sleep 1
$exe = "$dir\Musaid AI.exe"
Copy-Item $src $exe -Force
Get-ChildItem $releaseDir -Filter '*.dll' -ErrorAction SilentlyContinue | Copy-Item -Destination $dir -Force
Copy-Item "$root\src-tauri\icons\icon.ico" "$dir\icon.ico" -Force
$ws = New-Object -ComObject WScript.Shell
foreach ($lnk in @((Join-Path ([Environment]::GetFolderPath('Desktop')) 'Musaid AI.lnk'), (Join-Path ([Environment]::GetFolderPath('Programs')) 'Musaid AI.lnk'))) {
  $s = $ws.CreateShortcut($lnk); $s.TargetPath = $exe; $s.WorkingDirectory = $dir; $s.IconLocation = "$dir\icon.ico,0"; $s.Description = 'Musaid AI - agent harness'; $s.Save()
}
if ($Cdp) { $env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = '--remote-debugging-port=9223' }
Start-Process $exe -WorkingDirectory $dir
Write-Host "Installed: $exe"

