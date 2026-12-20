<#
.SYNOPSIS
  Build and install the `nasaq` command from this repository (Windows).

.DESCRIPTION
  Runs `cargo install --path apps/cli`, which puts nasaq.exe in %USERPROFILE%\.cargo\bin (on PATH
  after a normal Rust install). Afterwards, open any folder in a terminal and run `nasaq`.

.EXAMPLE
  powershell -ExecutionPolicy Bypass -File scripts\install.ps1
#>
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path

if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    Write-Error 'Rust is not installed. Install it from https://rustup.rs and run this again.'
}

cargo install --path (Join-Path $root 'apps\cli') --locked --force
if ($LASTEXITCODE -ne 0) { throw 'cargo install failed' }

# Skills (Hiraf): copy the repository's hiraf\ folder into the library NASAQ reads them from.
$hiraf = Join-Path $root 'hiraf'
if (Test-Path $hiraf) {
    $data = if ($env:NASAQ_DATA) { $env:NASAQ_DATA } else { Join-Path $env:LOCALAPPDATA 'nasaq' }
    $library = Join-Path $data 'warsha\hiraf'
    New-Item -ItemType Directory -Force $library | Out-Null
    Get-ChildItem $hiraf -Directory | ForEach-Object {
        $target = Join-Path $library $_.Name
        if (Test-Path $target) { Remove-Item -Recurse -Force $target }
        Copy-Item -Recurse $_.FullName $target
    }
    Write-Host "Skills copied to $library"
}

$bin = Join-Path $env:USERPROFILE '.cargo\bin'
if (-not (($env:PATH -split ';') -contains $bin)) {
    Write-Warning "$bin is not on PATH. Add it, or open a new terminal after installing Rust."
}
Write-Host ''
Write-Host 'Installed. Next:'
Write-Host '  nasaq provider add          # paste an API key once'
Write-Host '  cd <your project>; nasaq    # start a session there'
Write-Host '  nasaq --help                # all options'
