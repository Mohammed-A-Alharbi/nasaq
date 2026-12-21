<#
.SYNOPSIS
  Run the same checks as CI on this computer (NASAQ.md §4.4, docs/process/ci.md).

.EXAMPLE
  powershell -ExecutionPolicy Bypass -File scripts\check.ps1
.EXAMPLE
  .\scripts\check.ps1 rust site     # only some parts: rust, hub, site, desktop
#>
param([string[]]$Parts = @('rust', 'hub', 'site', 'desktop'))
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path

function Invoke-Step([string]$Name, [scriptblock]$Body) {
    Write-Host "`n== $Name" -ForegroundColor Cyan
    & $Body
    if ($LASTEXITCODE -ne 0) { throw "$Name failed (exit $LASTEXITCODE)" }
}

Push-Location $root
try {
    if ($Parts -contains 'rust') {
        Invoke-Step 'rust: fmt' { cargo fmt --all --check }
        Invoke-Step 'rust: clippy' { cargo clippy --workspace --all-targets --locked -- -D warnings }
        Invoke-Step 'rust: test' { cargo test --workspace --locked }
        Invoke-Step 'rust: xtask' { cargo xtask check }
    }
    if ($Parts -contains 'hub') {
        Push-Location apps\hub; try { Invoke-Step 'hub: test' { npm test } } finally { Pop-Location }
    }
    if ($Parts -contains 'site') {
        Push-Location apps\site
        try {
            if (-not (Test-Path node_modules)) { Invoke-Step 'site: install' { npm ci --no-fund --no-audit } }
            Invoke-Step 'site: test' { npm test }
            Invoke-Step 'site: build' { npm run build }
        } finally { Pop-Location }
    }
    if ($Parts -contains 'desktop') {
        if (Get-Command flutter -ErrorAction SilentlyContinue) {
            Push-Location apps\desktop
            try {
                Invoke-Step 'desktop: pub get' { flutter pub get }
                # Folders, not every file: the list of files outgrew the Windows command line. lib/brand is
                # a copy of brand/flutter and keeps its own formatting.
                $files = @(Get-ChildItem lib -Directory | Where-Object Name -ne 'brand' | ForEach-Object { "lib/$($_.Name)" }) +
                    @(Get-ChildItem lib -File -Filter *.dart | ForEach-Object { "lib/$($_.Name)" }) + @('test', 'tool')
                Invoke-Step 'desktop: format' { dart format --set-exit-if-changed @files }
                $a = Get-FileHash lib\brand\nasaq_theme.dart; $b = Get-FileHash ..\..\brand\flutter\nasaq_theme.dart
                if ($a.Hash -ne $b.Hash) { throw 'desktop: lib/brand/nasaq_theme.dart differs from brand/flutter' }
                Invoke-Step 'desktop: analyze' { flutter analyze }
                Invoke-Step 'desktop: test' { flutter test }
            } finally { Pop-Location }
        } else {
            Write-Host 'desktop: skipped (flutter not on PATH)' -ForegroundColor Yellow
        }
    }
    Write-Host "`nAll checks passed: $($Parts -join ', ')" -ForegroundColor Green
} finally {
    Pop-Location
}
