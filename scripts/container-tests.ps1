<#
.SYNOPSIS
  Run the tests that start real containers (names starting with a_real_container, ADR 0028).

.DESCRIPTION
  They pull a small image (alpine) and start containers, so they never run by default on a
  desktop; CI's Linux job runs them on every change. This script checks first that Docker answers
  with Linux containers (Docker Desktop on WSL 2) and that the disk has room.

.EXAMPLE
  powershell -ExecutionPolicy Bypass -File scripts\container-tests.ps1
.EXAMPLE
  .\scripts\container-tests.ps1 -MinFreeGB 30
#>
param([int]$MinFreeGB = $(if ($env:NASAQ_MIN_FREE_GB) { [int]$env:NASAQ_MIN_FREE_GB } else { 20 }))
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path

if (-not (Get-Command docker -ErrorAction SilentlyContinue)) {
    Write-Host "Docker isn't installed: nothing to run." -ForegroundColor Yellow; exit 2
}
$os = (& docker info --format '{{.OSType}}' 2>$null | Out-String).Trim()
if ($os -ne 'linux') {
    Write-Host "Docker doesn't answer with Linux containers (got '$os'): start Docker Desktop and try again." -ForegroundColor Yellow
    exit 2
}
# Docker Desktop keeps its images on the system drive (the WSL 2 disk); count both drives.
$drives = @((Split-Path -Qualifier $root), $env:SystemDrive) | Select-Object -Unique
$freeGB = ($drives | ForEach-Object {
        [math]::Floor((Get-PSDrive -Name $_.TrimEnd(':')).Free / 1GB)
    } | Measure-Object -Minimum).Minimum
if ($freeGB -lt $MinFreeGB) {
    Write-Host "Only $freeGB GB free; these tests want $MinFreeGB GB (-MinFreeGB to change it)." -ForegroundColor Yellow
    exit 2
}

Push-Location $root
try {
    Write-Host "Docker is up and $freeGB GB are free: running the real-container tests." -ForegroundColor Cyan
    $env:NASAQ_CONTAINER_TESTS = '1'
    $env:NASAQ_NOTIFY = 'off'
    $env:NASAQ_SOUND = 'off'
    cargo test --workspace --locked a_real_container -- --nocapture
    if ($LASTEXITCODE -ne 0) { throw "the real-container tests failed (exit $LASTEXITCODE)" }
}
finally {
    Remove-Item Env:NASAQ_CONTAINER_TESTS, Env:NASAQ_NOTIFY, Env:NASAQ_SOUND -ErrorAction SilentlyContinue
    Pop-Location
}
