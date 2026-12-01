# Build the Musaid AI (ARH) desktop installer: UI + release exe + NSIS setup.
# Usage: powershell -ExecutionPolicy Bypass -File package.ps1 [-Install]
param([switch]$Install)
$ErrorActionPreference = 'Continue'
$root = $PSScriptRoot
$gcc = Get-ChildItem "$env:LOCALAPPDATA\Temp\WinGet", "$root\..\toolchain" -Recurse -Filter gcc.exe -ErrorAction SilentlyContinue | Select-Object -First 1
if (-not $gcc) { throw 'gcc not found (WinLibs)' }
$env:PATH = "$($gcc.DirectoryName);$root\..\node-v26.5.0-win-x64;$env:USERPROFILE\.cargo\bin;$env:PATH"

Push-Location "$root\ui-react"; npm.cmd run build; $ui = $LASTEXITCODE; Pop-Location
if ($ui) { throw 'UI build failed' }

Push-Location $root
npx.cmd --yes @tauri-apps/cli@2 build --bundles nsis
$code = $LASTEXITCODE
Pop-Location
if ($code) { throw 'tauri build failed' }

$setup = Get-ChildItem "$root\src-tauri\target\release\bundle\nsis\*-setup.exe" | Sort-Object LastWriteTime -Descending | Select-Object -First 1
Write-Host "Installer: $($setup.FullName)"

if ($Install) {
  Get-Process arh, 'Musaid AI' -ErrorAction SilentlyContinue | Stop-Process -Force
  Start-Sleep 1
  Start-Process $setup.FullName -ArgumentList '/S' -Wait
  $exe = Get-ChildItem "$env:LOCALAPPDATA\Musaid AI\*.exe" -ErrorAction SilentlyContinue | Where-Object Name -notmatch 'uninstall' | Select-Object -First 1
  if (-not $exe) { throw 'install did not produce the app exe' }
  # Desktop shortcut with the product icon
  $lnk = Join-Path ([Environment]::GetFolderPath('Desktop')) 'Musaid AI.lnk'
  $ws = New-Object -ComObject WScript.Shell
  $s = $ws.CreateShortcut($lnk); $s.TargetPath = $exe.FullName; $s.WorkingDirectory = $exe.DirectoryName; $s.IconLocation = "$($exe.FullName),0"; $s.Description = 'Musaid AI'; $s.Save()
  Start-Process $exe.FullName
  Write-Host "Installed: $($exe.FullName)"
}
