# Build ARH (UI + Tauri app). Usage: powershell -ExecutionPolicy Bypass -File build.ps1 [-Release] [-Run]
param([switch]$Release, [switch]$Run)
$ErrorActionPreference = 'Continue'  # cargo/npm write progress to stderr; exit codes are checked instead
$root = $PSScriptRoot
$gcc = Get-ChildItem "$env:LOCALAPPDATA\Temp\WinGet", "$root\..\toolchain" -Recurse -Filter gcc.exe -ErrorAction SilentlyContinue | Select-Object -First 1
if (-not $gcc) { throw 'gcc not found (WinLibs). Install: winget install -e --id BrechtSanders.WinLibs.POSIX.UCRT' }
$env:PATH = "$($gcc.DirectoryName);$root\..\node-v26.5.0-win-x64;$env:USERPROFILE\.cargo\bin;$env:PATH"

Push-Location "$root\ui-react"
npm.cmd run build
if ($LASTEXITCODE) { throw 'UI build failed' }
Pop-Location

if ($Run) { Get-Process arh -ErrorAction SilentlyContinue | Stop-Process -Force; Start-Sleep 1 }
$profile = if ($Release) { 'release' } else { 'debug' }
$exe = "$root\src-tauri\target\$profile\arh.exe"
# A running exe can't be overwritten but can be renamed: lets us build while the app is open.
if (Test-Path $exe) { Remove-Item "$exe.old" -Force -ErrorAction SilentlyContinue; Rename-Item $exe "arh.exe.old" -ErrorAction SilentlyContinue }
Push-Location "$root\src-tauri"
if ($Release) { cargo build --release } else { cargo build }
$code = $LASTEXITCODE
Pop-Location
if ($code) {
  if (-not (Test-Path $exe) -and (Test-Path "$exe.old")) { Rename-Item "$exe.old" 'arh.exe' }
  throw 'cargo build failed'
}
Write-Host "Built $exe"

if ($Run) {
  Get-Process arh -ErrorAction SilentlyContinue | Stop-Process -Force
  Start-Sleep -Milliseconds 800
  $env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = '--remote-debugging-port=9223'
  Start-Process $exe -WorkingDirectory "$root\src-tauri"
  Write-Host 'ARH started (CDP on 9223)'
}

