<#
.SYNOPSIS
  Build a ready-to-run NASAQ folder and zip for Windows: the engine, the built-in skills and the
  desktop app together.

.DESCRIPTION
  Builds `nasaq` in release mode and, when Flutter is available, the desktop app; then puts them in
  dist\nasaq-<version>-windows-x64\ with the `hiraf` folder beside nasaq.exe (NASAQ copies those
  skills into the user's library on first run) and zips it. Unzip anywhere and run
  `nasaq_desktop.exe`, or `nasaq.exe` from a terminal; nothing needs admin rights.

.PARAMETER NoDesktop
  Package only the terminal app.

.EXAMPLE
  powershell -ExecutionPolicy Bypass -File scripts\package.ps1
#>
param([switch]$NoDesktop)
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path

$version = (Select-String -Path (Join-Path $root 'Cargo.toml') -Pattern '^version\s*=\s*"([^"]+)"' |
    Select-Object -First 1).Matches[0].Groups[1].Value
$name = "nasaq-$version-windows-x64"
$dist = Join-Path $root 'dist'
$out = Join-Path $dist $name
if (Test-Path $out) { Remove-Item -Recurse -Force $out }
New-Item -ItemType Directory -Force $out | Out-Null

cargo build --release --locked -p nasaq-cli --manifest-path (Join-Path $root 'Cargo.toml')
if ($LASTEXITCODE -ne 0) { throw 'building nasaq failed' }

if (-not $NoDesktop) {
    $flutter = Get-Command flutter -ErrorAction SilentlyContinue
    if ($flutter) {
        Push-Location (Join-Path $root 'apps\desktop')
        try {
            flutter build windows --release
            if ($LASTEXITCODE -ne 0) { throw 'building the desktop app failed' }
        } finally { Pop-Location }
        Copy-Item -Recurse (Join-Path $root 'apps\desktop\build\windows\x64\runner\Release\*') $out
    } else {
        Write-Warning 'Flutter is not on PATH: packaging the terminal app only.'
    }
}

Copy-Item (Join-Path $root 'target\release\nasaq.exe') $out
Copy-Item (Join-Path $root 'README.md'), (Join-Path $root 'LICENSE') $out
$skills = Join-Path $out 'hiraf'
New-Item -ItemType Directory $skills | Out-Null
Get-ChildItem (Join-Path $root 'hiraf') -Directory | Where-Object { $_.Name -ne 'tests' } | ForEach-Object {
    Copy-Item -Recurse $_.FullName (Join-Path $skills $_.Name)
}
Get-ChildItem $skills -Recurse -Directory -Filter '__pycache__' | Remove-Item -Recurse -Force

$zip = "$out.zip"
if (Test-Path $zip) { Remove-Item -Force $zip }
Compress-Archive -Path $out -DestinationPath $zip
Write-Host ''
Write-Host "Packaged $zip"
Write-Host 'Unzip it anywhere, then run nasaq_desktop.exe (or nasaq.exe in a terminal).'
