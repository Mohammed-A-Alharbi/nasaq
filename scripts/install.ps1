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

# Skills (Hiraf): bring the library's built-in Hiraf up to date from the repository's hiraf\
# folder. New or newer ones are copied; versions you installed yourself are kept.
$hiraf = Join-Path $root 'hiraf'
$cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $env:USERPROFILE '.cargo' }
$nasaq = Join-Path $cargoHome 'bin\nasaq.exe'
if (Test-Path $hiraf) {
    & $nasaq hirfa sync $hiraf
    if ($LASTEXITCODE -ne 0) { throw 'copying the skills failed' }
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
