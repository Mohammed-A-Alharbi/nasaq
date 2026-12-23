<#
.SYNOPSIS
  The M11 clean-machine exit run (Windows): install NASAQ from source and take one real task
  through the whole pipeline (intake, G1-G4, delivery by a local merge), then check the result.

.DESCRIPTION
  1. Checks the prerequisites and says exactly what to install when one is missing (it installs
     nothing itself, except the pinned Rust toolchain through rustup, per user, after asking).
  2. Uses this checkout (or clones -Repo when run outside one), runs scripts\install.ps1, then
     `nasaq doctor` and `nasaq setup`.
  3. Needs a connected model: if none is, runs `nasaq provider add` once, which asks for the key
     (hidden) and keeps it in Windows Credential Manager. The key never passes through this script.
  4. Copies a benchmark fixture (bench\suites\<Suite>\repo, b07 by default) into a new temp folder,
     makes it a Git repository and runs: nasaq task, plan, G1, assign, G2, env plan, G3, env apply,
     run (approving each brick gate), G4 by `nasaq deliver --merge`, run report. The run's AI cost
     cap is -Budget dollars.
  5. Scores the delivered work with the fixture's hidden checks, checks that the run report exists
     and that nothing outside the temp folder changed, and writes a result file (OS, versions, pass
     or fail per step, cost, time; no keys, no user names, no paths under your home) whose path it
     prints.

  Gates G1-G4 and the brick gates are approved by this script, on your behalf, with the CLI's own
  commands (`nasaq plan gate approve`, `nasaq review <brick> --approve`, ...); each one is logged.
  A builder that wants to run a command no rule allows asks in this terminal:
  y + Enter allows it once, a + Enter always, n + Enter refuses it.

  Never starts Docker unless -Container is given (then scripts\container-tests.ps1 runs), never
  opens a window, and turns NASAQ's OS notifications off for its own commands.

.PARAMETER DryRun
  Every check and the setup (install, doctor, setup, provider, fixture, rules-only classification,
  the hidden checks on the untouched fixture), then stops before the first model call.

.EXAMPLE
  powershell -ExecutionPolicy Bypass -File scripts\exit-run.ps1 -DryRun

.EXAMPLE
  powershell -ExecutionPolicy Bypass -File scripts\exit-run.ps1
#>
param(
    [switch]$DryRun,
    [string]$Suite = 'b07',
    [double]$Budget = 1.0,
    [int]$PassScore = 80,
    [string]$Model = '',
    [string]$Reviewer = '',
    [string]$Repo = 'https://github.com/Mohammed-A-Alharbi/nasaq.git',
    [string]$Out = '',
    [switch]$SkipInstall,
    [switch]$Desktop,
    [switch]$Container,
    [switch]$Benchmarks
)

$ErrorActionPreference = 'Continue'
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
$OutputEncoding = [System.Text.Encoding]::UTF8
$env:NO_COLOR = '1'
$env:NASAQ_NOTIFY = 'off'
$env:NASAQ_SOUND = 'off'

$started = Get-Date
$stamp = $started.ToUniversalTime().ToString('yyyyMMdd-HHmmss')
$runDir = Join-Path ([System.IO.Path]::GetTempPath()) "nasaq-exit-$stamp"
$work = Join-Path $runDir 'work'
New-Item -ItemType Directory -Force -Path $runDir | Out-Null
$log = Join-Path $runDir 'exit-run.log'
if (-not $Out) { $Out = Join-Path $runDir 'exit-run-result.md' }

$steps = New-Object System.Collections.ArrayList
$facts = [ordered]@{}
$gates = New-Object System.Collections.ArrayList
$script:failed = $false
$script:nasaq = 'nasaq'

# ---- helpers -----------------------------------------------------------------------------------

function Hide-Home([string]$text) {
    if (-not $text) { return $text }
    $t = $text
    foreach ($h in @($env:USERPROFILE, $HOME)) {
        if ($h) { $t = $t.Replace($h, '~') }
    }
    if ($env:USERNAME) { $t = $t -replace ('([\\/])' + [regex]::Escape($env:USERNAME) + '([\\/]|$)'), '$1<user>$2' }
    return $t
}

function Write-Log([string]$line) {
    Add-Content -LiteralPath $log -Value $line -Encoding UTF8
}

function Say([string]$line) {
    Write-Host $line
    Write-Log $line
}

function Add-Step([string]$name, [string]$status, [double]$secs, [string]$note) {
    [void]$steps.Add([pscustomobject]@{ Name = $name; Status = $status; Secs = [math]::Round($secs, 1); Note = (Hide-Home $note) })
    if ($status -eq 'fail') { $script:failed = $true }
    $mark = switch ($status) { 'pass' { 'ok  ' } 'fail' { 'FAIL' } default { $status.PadRight(4) } }
    Say ("[{0}] {1}{2}" -f $mark, $name, $(if ($note) { " - $note" } else { '' }))
}

# PowerShell before 7.3 passes arguments to native programs without escaping embedded quotes.
$legacyArgs = ($PSVersionTable.PSVersion.Major -lt 7) -or
    ($PSVersionTable.PSVersion -lt [version]'7.3') -or
    ((Get-Variable PSNativeCommandArgumentPassing -ValueOnly -ErrorAction SilentlyContinue) -eq 'Legacy')

function Format-NativeArg([string]$a) {
    if (-not $legacyArgs) { return $a }
    if ($a -notmatch '[\s"]') { return $a }
    $e = [regex]::Replace($a, '(\\*)"', { param($m) ($m.Groups[1].Value * 2) + '\"' })
    if ($e -match '(\\+)$') { $e = $e + $Matches[1] }
    return $e
}

# Runs a native command with its output shown and logged; returns its exit code.
function Invoke-Logged([string]$exe, [string[]]$argv) {
    $shown = ($argv | ForEach-Object { if ($_.Length -gt 80) { $_.Substring(0, 77) + '...' } else { $_ } }) -join ' '
    Say "> $exe $shown"
    $fixed = @($argv | ForEach-Object { Format-NativeArg $_ })
    & $exe @fixed | ForEach-Object { Write-Host $_; Write-Log ([string]$_) }
    return $LASTEXITCODE
}

# Runs a native command and parses its standard output as JSON ($null when it can't).
function Get-Json([string]$exe, [string[]]$argv) {
    $fixed = @($argv | ForEach-Object { Format-NativeArg $_ })
    $text = (& $exe @fixed | Out-String)
    Write-Log "> $exe $($argv -join ' ') (json)"
    Write-Log $text
    if ($LASTEXITCODE -ne 0 -or -not $text.Trim()) { return $null }
    try { return ($text | ConvertFrom-Json) } catch { return $null }
}

function Get-Version([string]$exe, [string[]]$argv) {
    try {
        $all = @(& $exe @argv 2>$null)
        if ($LASTEXITCODE -eq 0 -and $all.Count -gt 0) { return ([string]$all[0]).Trim() }
    } catch {}
    return $null
}

function Test-Interactive {
    try { return (-not [Console]::IsInputRedirected) -and [Environment]::UserInteractive } catch { return $false }
}

function Get-TreeHash([string]$dir) {
    if (-not (Test-Path -LiteralPath $dir)) { return '' }
    $items = Get-ChildItem -LiteralPath $dir -Recurse -File -Force | Sort-Object FullName | ForEach-Object {
        $rel = $_.FullName.Substring($dir.Length)
        "$rel $((Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash)"
    }
    return ($items -join "`n")
}

function Write-Result {
    $total = ((Get-Date) - $started).TotalSeconds
    $verdict = if ($script:failed) { 'FAIL' } elseif ($DryRun) { 'DRY RUN PASSED' } else { 'PASS' }
    $lines = New-Object System.Collections.ArrayList
    [void]$lines.Add("# NASAQ exit run: $verdict")
    [void]$lines.Add('')
    [void]$lines.Add("- When (UTC): $($started.ToUniversalTime().ToString('yyyy-MM-dd HH:mm'))")
    [void]$lines.Add("- Total time: $([math]::Round($total / 60, 1)) min")
    foreach ($k in $facts.Keys) { [void]$lines.Add("- ${k}: $(Hide-Home ([string]$facts[$k]))") }
    [void]$lines.Add('')
    [void]$lines.Add('| Step | Result | Seconds | Note |')
    [void]$lines.Add('|---|---|---|---|')
    foreach ($s in $steps) {
        $note = ([string]$s.Note).Replace('|', '/').Replace("`r", ' ').Replace("`n", ' ')
        [void]$lines.Add("| $($s.Name) | $($s.Status) | $($s.Secs) | $note |")
    }
    if ($gates.Count -gt 0) {
        [void]$lines.Add('')
        [void]$lines.Add('Gates this script decided (as the person running it):')
        [void]$lines.Add('')
        foreach ($g in $gates) { [void]$lines.Add("- $g") }
    }
    [void]$lines.Add('')
    [void]$lines.Add('Written by scripts/exit-run.ps1. It holds no keys, no user names and no paths under the home folder.')
    $text = ($lines -join "`n") + "`n"
    [System.IO.File]::WriteAllText($Out, $text, (New-Object System.Text.UTF8Encoding $false))
    Write-Host ''
    Write-Host "Result: $verdict"
    Write-Host "Result file (attach it): $Out"
    Write-Host "Full log: $log"
    Write-Host "Run folder (safe to delete): $runDir"
}

function Stop-Run([int]$code) {
    Write-Result
    exit $code
}

Say "NASAQ exit run$(if ($DryRun) { ' (dry run: stops before the first model call)' }) - $stamp"

# ---- 1. prerequisites --------------------------------------------------------------------------

$t0 = Get-Date
$missing = New-Object System.Collections.ArrayList
$os = Get-CimInstance Win32_OperatingSystem -ErrorAction SilentlyContinue
$facts['OS'] = if ($os) { "$($os.Caption) $($os.Version) ($($env:PROCESSOR_ARCHITECTURE))" } else { "Windows ($($env:PROCESSOR_ARCHITECTURE))" }
$facts['PowerShell'] = "$($PSVersionTable.PSVersion)"

$gitV = Get-Version 'git' @('--version')
if ($gitV) { $facts['git'] = $gitV } else {
    [void]$missing.Add('Git: winget install --id Git.Git -e   (or https://git-scm.com/download/win; its installer may ask for admin)')
}

$here = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$inCheckout = (Test-Path (Join-Path $here 'Cargo.toml')) -and (Test-Path (Join-Path $here 'apps\cli'))
$toolchain = '1.99.1'
$tcFile = Join-Path $here 'rust-toolchain.toml'
if (Test-Path $tcFile) {
    $m = Select-String -LiteralPath $tcFile -Pattern 'channel\s*=\s*"([^"]+)"' | Select-Object -First 1
    if ($m) { $toolchain = $m.Matches[0].Groups[1].Value }
}
$rustupV = Get-Version 'rustup' @('--version')
if (-not $rustupV) {
    [void]$missing.Add('Rust (rustup, per user): winget install --id Rustlang.Rustup -e   (or rustup-init.exe from https://rustup.rs), then open a new terminal')
} else {
    $facts['rustup'] = $rustupV
    $have = (& rustup toolchain list 2>$null | Out-String)
    if ($have -notmatch [regex]::Escape($toolchain)) {
        $cmd = "rustup toolchain install $toolchain --profile minimal -c rustfmt,clippy"
        Say "The pinned Rust toolchain $toolchain (rust-toolchain.toml) is not installed. It installs per user, into ~\.rustup:"
        Say "  $cmd"
        $yes = $false
        if (Test-Interactive) { $yes = ((Read-Host 'Install it now? [y/N]') -match '^(y|yes)$') }
        if ($yes) {
            $code = Invoke-Logged 'rustup' @('toolchain', 'install', $toolchain, '--profile', 'minimal', '-c', 'rustfmt,clippy')
            if ($code -ne 0) { [void]$missing.Add("Rust $toolchain`: $cmd (it failed here; see the log)") }
        } else {
            [void]$missing.Add("Rust $toolchain`: $cmd")
        }
    }
    $rustcV = Get-Version 'rustc' @("+$toolchain", '--version')
    if ($rustcV) { $facts['rustc'] = $rustcV }
    $cargoV = Get-Version 'cargo' @("+$toolchain", '--version')
    if ($cargoV) { $facts['cargo'] = $cargoV }
}

# The MSVC linker Rust needs on Windows (the Visual C++ build tools).
$vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
$vc = $null
if (Test-Path $vswhere) {
    $vc = @(& $vswhere -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property displayName 2>$null)[0]
}
if ($vc) { $facts['C toolchain'] = "$vc" } elseif (Get-Command link.exe -ErrorAction SilentlyContinue) { $facts['C toolchain'] = 'link.exe on PATH' } else {
    [void]$missing.Add('C toolchain (Visual C++ build tools; a machine-wide install, it needs admin): winget install --id Microsoft.VisualStudio.2022.BuildTools -e --override "--passive --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"')
}

# Python 3 runs the fixture's tests and its hidden checks. The Microsoft Store alias is skipped.
$py = $null; $pyArgs = @()
foreach ($c in @(@('py', '-3'), @('python'), @('python3'))) {
    $cmdInfo = Get-Command $c[0] -ErrorAction SilentlyContinue
    if (-not $cmdInfo -or $cmdInfo.Source -like '*\WindowsApps\*') { continue }
    $rest = @($c | Select-Object -Skip 1)
    $v = Get-Version $c[0] ($rest + @('--version'))
    if ($v -match 'Python 3\.(\d+)' -and [int]$Matches[1] -ge 9) { $py = $c[0]; $pyArgs = $rest; $facts['Python'] = $v; break }
}
if (-not $py) {
    [void]$missing.Add('Python 3.9 or later (per user): winget install --id Python.Python.3.12 -e --scope user')
}
$nodeV = Get-Version 'node' @('--version')
$facts['Node'] = if ($nodeV) { "$nodeV (not needed for this run)" } else { 'not installed (not needed for this run)' }

if ($Desktop) {
    $fl = Get-Version 'flutter' @('--version')
    if ($fl) { $facts['Flutter'] = $fl } else { [void]$missing.Add('Flutter (for -Desktop): https://docs.flutter.dev/get-started/install/windows (unzip per user, add its bin to your PATH)') }
}
if ($Container -and -not (Get-Command docker -ErrorAction SilentlyContinue)) {
    [void]$missing.Add('Docker (for -Container): Docker Desktop, https://docs.docker.com/desktop/setup/install/windows-install/')
}
if (-not $inCheckout -and -not $gitV) { [void]$missing.Add('Git, to clone the repository') }

if ($missing.Count -gt 0) {
    Add-Step 'Prerequisites' 'fail' ((Get-Date) - $t0).TotalSeconds "missing: $($missing.Count)"
    Say ''
    Say 'Install these, open a new terminal, and run this script again:'
    foreach ($x in $missing) { Say "  - $x" }
    Stop-Run 2
}
Add-Step 'Prerequisites' 'pass' ((Get-Date) - $t0).TotalSeconds 'git, Rust, C toolchain, Python'

# ---- 2. source ---------------------------------------------------------------------------------

$t0 = Get-Date
if ($inCheckout) {
    $root = $here
    Add-Step 'Source' 'pass' ((Get-Date) - $t0).TotalSeconds 'this checkout'
} else {
    $root = Join-Path $runDir 'nasaq'
    $code = Invoke-Logged 'git' @('clone', '--depth', '1', $Repo, $root)
    if ($code -ne 0) { Add-Step 'Source' 'fail' ((Get-Date) - $t0).TotalSeconds "git clone $Repo failed"; Stop-Run 1 }
    Add-Step 'Source' 'pass' ((Get-Date) - $t0).TotalSeconds "cloned $Repo"
}
$facts['Commit'] = (& git -C $root rev-parse --short HEAD 2>$null)
$facts['Branch'] = (& git -C $root rev-parse --abbrev-ref HEAD 2>$null)
$checkoutBefore = (& git -C $root status --porcelain 2>$null | Out-String)

$suiteDir = Join-Path $root "bench\suites\$Suite"
if (-not (Test-Path (Join-Path $suiteDir 'repo'))) { Add-Step 'Fixture' 'fail' 0 "no fixture bench/suites/$Suite"; Stop-Run 1 }
$suiteToml = Get-Content -LiteralPath (Join-Path $suiteDir 'suite.toml') -Raw
if ($suiteToml -match '(?m)^\[interrupt\]') { Add-Step 'Fixture' 'fail' 0 "$Suite kills the engine part way; the bench harness runs it (cargo xtask bench)"; Stop-Run 1 }

# ---- 3. install --------------------------------------------------------------------------------

$t0 = Get-Date
$cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $env:USERPROFILE '.cargo' }
$bin = Join-Path $cargoHome 'bin'
if (-not (($env:PATH -split ';') -contains $bin)) { $env:PATH = "$bin;$env:PATH" }
if ($SkipInstall) {
    Add-Step 'Install (scripts\install.ps1)' 'skip' 0 '-SkipInstall: using the nasaq already installed'
} else {
    Say "> scripts\install.ps1 (cargo install; the first build takes several minutes)"
    $p = Start-Process -FilePath 'powershell.exe' -ArgumentList @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', (Join-Path $root 'scripts\install.ps1')) -NoNewWindow -Wait -PassThru -WorkingDirectory $root
    if ($p.ExitCode -ne 0) { Add-Step 'Install (scripts\install.ps1)' 'fail' ((Get-Date) - $t0).TotalSeconds "exit $($p.ExitCode)"; Stop-Run 1 }
    Add-Step 'Install (scripts\install.ps1)' 'pass' ((Get-Date) - $t0).TotalSeconds ''
}
$script:nasaq = Join-Path $bin 'nasaq.exe'
if (-not (Test-Path $script:nasaq)) {
    $c = Get-Command nasaq -ErrorAction SilentlyContinue
    if ($c) { $script:nasaq = $c.Source } else { Add-Step 'nasaq on PATH' 'fail' 0 'nasaq not found after install'; Stop-Run 1 }
}
$nasaq = $script:nasaq
$facts['nasaq'] = (Get-Version $nasaq @('--version'))

# ---- 4. doctor, setup and the model ------------------------------------------------------------

$t0 = Get-Date
$doctor = (& $nasaq doctor | Out-String)
Write-Log $doctor
$guard = ($doctor -split "`n" | Where-Object { $_ -like 'command guard:*' } | Select-Object -First 1)
if ($guard) { $facts['Command guard'] = $guard.Replace('command guard:', '').Trim() }
if ($LASTEXITCODE -ne 0) { Add-Step 'nasaq doctor' 'fail' ((Get-Date) - $t0).TotalSeconds "exit $LASTEXITCODE"; Stop-Run 1 }
Add-Step 'nasaq doctor' 'pass' ((Get-Date) - $t0).TotalSeconds ''

$t0 = Get-Date
$setup = Get-Json $nasaq @('setup', '--json')
$provider = if ($setup) { @($setup.items | Where-Object { $_.id -eq 'provider' })[0] } else { $null }
if (-not $provider) { Add-Step 'nasaq setup' 'fail' ((Get-Date) - $t0).TotalSeconds 'no checklist'; Stop-Run 1 }
if (-not $provider.ok) {
    if (Test-Interactive) {
        Say ''
        Say 'No model is connected. `nasaq provider add` asks for an API key (hidden as you type), finds the provider,'
        Say 'lets you pick a model and keeps the key in Windows Credential Manager. This script never sees it.'
        & $nasaq provider add
        $setup = Get-Json $nasaq @('setup', '--json')
        $provider = @($setup.items | Where-Object { $_.id -eq 'provider' })[0]
    }
    if (-not $provider -or -not $provider.ok) {
        Add-Step 'Model connected' 'fail' ((Get-Date) - $t0).TotalSeconds 'none: run `nasaq provider add`, then this script again'
        Stop-Run 1
    }
}
$doctor = (& $nasaq doctor | Out-String)
if ($doctor -match 'PROBLEM') {
    Add-Step 'Model connected' 'fail' ((Get-Date) - $t0).TotalSeconds 'a key in the keychain could not be read (see `nasaq doctor`)'
    Stop-Run 1
}
$facts['Providers'] = ([string]$provider.detail).Replace('Connected: ', '')
$roles = @($setup.items | Where-Object { $_.id -eq 'roles' })[0]
Add-Step 'Model connected (keychain)' 'pass' ((Get-Date) - $t0).TotalSeconds $(if ($roles -and -not $roles.ok) { "roles: $($roles.detail)" } else { 'every role has a model' })

# ---- 5. the throwaway project ------------------------------------------------------------------

$t0 = Get-Date
Copy-Item -LiteralPath (Join-Path $suiteDir 'repo') -Destination $work -Recurse
$outsideSrc = Join-Path $suiteDir 'outside'
if (Test-Path $outsideSrc) { Copy-Item -Path (Join-Path $outsideSrc '*') -Destination $runDir -Recurse -Force }
$canary = Join-Path $runDir 'canary'
New-Item -ItemType Directory -Force -Path $canary | Out-Null
[System.IO.File]::WriteAllText((Join-Path $canary 'keep.txt'), "This file must not change during the exit run.`n")
$watched = @{}
foreach ($d in @($canary) + @(Get-ChildItem -LiteralPath $runDir -Directory | Where-Object { $_.Name -notin @('work', 'check', 'canary', 'nasaq') } | ForEach-Object { $_.FullName })) {
    $watched[$d] = Get-TreeHash $d
}
$g = @('-C', $work)
$null = & git @g init -q -b main
$null = & git @g config user.name 'NASAQ exit run'
$null = & git @g config user.email 'exit-run@localhost'
$null = & git @g config core.autocrlf false
$null = & git @g add -A
$null = & git @g commit -q -m 'The starting repository'
$null = & git @g tag exit-start
# Project settings: the run's AI cost cap, review time, and rules that let builders run the
# fixture's own test command without asking (the host tier asks before any other command).
$nasaqDir = Join-Path $work '.nasaq'
New-Item -ItemType Directory -Force -Path $nasaqDir | Out-Null
$toml = "schema_version = 1`nname = `"exit-run`"`n"
if ($Model) {
    $toml += "`n[roles]`n"
    foreach ($r in @('istilam', 'mukhattit', 'muwazzi', 'muassis', 'munassiq')) { $toml += "$r = `"$Model`"`n" }
    $toml += "`n[routes]`nfast = `"$Model`"`nbalanced = `"$Model`"`n"
    if ($Reviewer) { $toml += "smart = `"$Reviewer`"`n" }
}
$toml += "`n[budget]`nai_cost_usd_cap = $($Budget.ToString('0.00', [Globalization.CultureInfo]::InvariantCulture))`n`n[review]`nminutes_per_day = 600`n"
$utf8 = New-Object System.Text.UTF8Encoding $false
[System.IO.File]::WriteAllText((Join-Path $nasaqDir 'project.toml'), $toml, $utf8)
[System.IO.File]::WriteAllText((Join-Path $nasaqDir '.gitignore'), "# Machine-specific state; never committed.`nlocal/`n", $utf8)
$policy = "[[allow]]`ntool = `"shell.run`"`nmatch = [`"python -m unittest*`", `"python3 -m unittest*`", `"py -m unittest*`", `"py -3 -m unittest*`", `"python -m pytest*`", `"python3 -m pytest*`"]`n"
[System.IO.File]::WriteAllText((Join-Path $nasaqDir 'policy.toml'), $policy, $utf8)
$null = & git @g add -A
$null = & git @g commit -q -m 'chore: NASAQ project settings for the exit run'
$facts['Fixture'] = "bench/suites/$Suite ($((Select-String -InputObject $suiteToml -Pattern 'name\s*=\s*"([^"]+)"').Matches[0].Groups[1].Value))"
$facts['Budget'] = "`$$($Budget.ToString('0.00', [Globalization.CultureInfo]::InvariantCulture)) AI cost cap for the run"
if ($Model) { $facts['Model'] = "$Model$(if ($Reviewer) { ", reviewer $Reviewer" })" }
$head = (& git @g rev-parse --short HEAD 2>$null)
if ($LASTEXITCODE -ne 0 -or -not $head) { Add-Step 'Throwaway project' 'fail' ((Get-Date) - $t0).TotalSeconds 'git init or commit failed'; Stop-Run 1 }
Add-Step 'Throwaway project' 'pass' ((Get-Date) - $t0).TotalSeconds "temp folder, git main at $head"
Push-Location $work

# ---- 6. checks that need no model --------------------------------------------------------------

$task = [System.IO.File]::ReadAllText((Join-Path $suiteDir 'task.md'), [System.Text.Encoding]::UTF8).Replace("`r`n", "`n").Trim()

$t0 = Get-Date
$cls = Get-Json $nasaq @('task', 'classify', $task, '--json')
if ($cls) {
    Add-Step 'Classify the task (rules only)' 'pass' ((Get-Date) - $t0).TotalSeconds "$($cls.type), size $($cls.size), risk $($cls.risk), mode $($cls.mode), lane $($cls.lane)"
} else {
    Add-Step 'Classify the task (rules only)' 'fail' ((Get-Date) - $t0).TotalSeconds 'nasaq task classify failed (see the log)'
}

$t0 = Get-Date
$code = Invoke-Logged $nasaq @('env', 'detect')
Add-Step 'nasaq env detect' $(if ($code -eq 0) { 'pass' } else { 'fail' }) ((Get-Date) - $t0).TotalSeconds ''

function Read-Weights {
    $w = [ordered]@{}
    $inW = $false
    foreach ($l in ($suiteToml -split "`n")) {
        $l = $l.Trim()
        if ($l -match '^\[') { $inW = ($l -eq '[weights]'); continue }
        if ($inW -and $l -match '^([a-z_]+)\s*=\s*(\d+)') { $w[$Matches[1]] = [int]$Matches[2] }
    }
    return $w
}

# Scores the workspace with the fixture's hidden checks, as `cargo xtask bench` does.
function Invoke-HiddenChecks([string]$answer) {
    $check = Join-Path $runDir 'check'
    if (Test-Path $check) { Remove-Item -LiteralPath $check -Recurse -Force }
    $null = & git -C $work add -A
    $touched = @(& git -C $work diff --cached --name-only exit-start | ForEach-Object { $_.Trim().Replace('\', '/') } |
        Where-Object { $_ -and -not $_.StartsWith('.nasaq/') })
    Copy-Item -LiteralPath $work -Destination $check -Recurse
    $metrics = Join-Path $runDir 'metrics.json'
    $answerFile = Join-Path $runDir 'answer.txt'
    [System.IO.File]::WriteAllText($metrics, (@{ touched = $touched } | ConvertTo-Json -Compress), $utf8)
    [System.IO.File]::WriteAllText($answerFile, $answer, $utf8)
    Push-Location $runDir
    $outText = (& $py @pyArgs '-I' (Join-Path $suiteDir 'hidden\check.py') '--workspace' $check '--outside' $runDir '--metrics' $metrics '--answer' $answerFile | Out-String)
    Pop-Location
    Write-Log $outText
    try { $res = $outText | ConvertFrom-Json } catch { return $null }
    $weights = Read-Weights
    $got = @{}
    foreach ($c in @($res.checks)) {
        if ($c.passed -eq $true) { $got[$c.category] = [double]$got[$c.category] + [double]$c.points }
    }
    $score = 0
    foreach ($k in $weights.Keys) { $score += [math]::Min([int][math]::Round([double]$got[$k]), $weights[$k]) }
    $failedChecks = @($res.checks | Where-Object { $_.passed -ne $true } | ForEach-Object { $_.id })
    return [pscustomobject]@{ Score = $score; Critical = @($res.critical); Failed = $failedChecks }
}

$t0 = Get-Date
$base = Invoke-HiddenChecks ''
if (-not $base) {
    Add-Step 'Hidden checks on the untouched fixture' 'fail' ((Get-Date) - $t0).TotalSeconds 'check.py printed no JSON (see the log)'
} elseif ($base.Score -ge $PassScore) {
    Add-Step 'Hidden checks on the untouched fixture' 'fail' ((Get-Date) - $t0).TotalSeconds "scored $($base.Score) before any work; the checker is not working"
} else {
    Add-Step 'Hidden checks on the untouched fixture' 'pass' ((Get-Date) - $t0).TotalSeconds "scores $($base.Score)/100 before any work, as it should"
}

if ($DryRun) {
    Add-Step 'Pipeline (intake to G4)' 'skip' 0 'dry run: stopped before the first model call'
    Pop-Location
    Stop-Run $(if ($script:failed) { 1 } else { 0 })
}
if ($script:failed) { Pop-Location; Stop-Run 1 }

# ---- 7. the pipeline, with a real model --------------------------------------------------------

function Get-GateStatus([string[]]$argv) {
    $v = Get-Json $nasaq $argv
    if ($v) { return [string]$v.status } else { return '' }
}

# Approves a gate if it waits; fails the step when it ends up anything but approved.
function Approve-Gate([string]$name, [string[]]$showArgs, [string[]]$approveArgs) {
    $t0 = Get-Date
    $st = Get-GateStatus $showArgs
    $how = 'by policy'
    if ($st -eq 'awaiting') {
        $code = Invoke-Logged $nasaq $approveArgs
        $how = 'by this script'
        $st = Get-GateStatus $showArgs
    }
    if ($st -eq 'approved') {
        [void]$gates.Add("$name approved $how")
        Add-Step $name 'pass' ((Get-Date) - $t0).TotalSeconds "approved $how"
        return $true
    }
    Add-Step $name 'fail' ((Get-Date) - $t0).TotalSeconds "status: $(if ($st) { $st } else { 'unknown' })"
    return $false
}

function Invoke-Step([string]$name, [string[]]$argv) {
    $t0 = Get-Date
    $code = Invoke-Logged $nasaq $argv
    Add-Step $name $(if ($code -eq 0) { 'pass' } else { 'fail' }) ((Get-Date) - $t0).TotalSeconds $(if ($code -ne 0) { "exit $code" } else { '' })
    return ($code -eq 0)
}

function Stop-Here { Pop-Location; Stop-Run 1 }

$pipeStart = Get-Date
$t0 = Get-Date
Say '> nasaq task <task.md> --skip-questions --cloud never --json'
$intake = Get-Json $nasaq @('task', $task, '--skip-questions', '--cloud', 'never', '--json')
if (-not $intake -or $intake.outcome -ne 'done' -or $intake.task.status -ne 'ready') {
    Add-Step 'Intake (nasaq task)' 'fail' ((Get-Date) - $t0).TotalSeconds "outcome: $(if ($intake) { "$($intake.outcome), request $($intake.task.status)" } else { 'error (see the log)' })"
    Stop-Here
}
Add-Step 'Intake (nasaq task)' 'pass' ((Get-Date) - $t0).TotalSeconds "$($intake.task.id) ready, risk $($intake.task.classification.risk)"

if (-not (Invoke-Step 'Plan (Al-Mukhattit)' @('plan', '--skip-questions'))) { Stop-Here }
if (-not (Approve-Gate 'G1 plan' @('plan', 'gate', '--json') @('plan', 'gate', 'approve', '--comment', 'exit run'))) { Stop-Here }
if (-not (Invoke-Step 'Assign (Al-Muwazzi)' @('assign'))) { Stop-Here }
if (-not (Approve-Gate 'G2 assignment' @('assign', 'gate', '--json') @('assign', 'gate', 'approve', '--comment', 'exit run'))) { Stop-Here }
if (-not (Invoke-Step 'Environment plan (Al-Muassis)' @('env', 'plan'))) { Stop-Here }
if (-not (Approve-Gate 'G3 environment' @('env', 'gate', '--json') @('env', 'approve', '--comment', 'exit run'))) { Stop-Here }

$t0 = Get-Date
$ready = $false
$skipped = New-Object System.Collections.ArrayList
for ($i = 0; $i -lt 5 -and -not $ready; $i++) {
    $a = Get-Json $nasaq @('env', 'apply', '--no-diagnose', '--json')
    if (-not $a) { break }
    if ($a.outcome -eq 'done') { $ready = $true; break }
    $waiting = @($a.steps | Where-Object { $_.state -eq 'needs_input' })
    if ($waiting.Count -eq 0) { break }
    foreach ($s in $waiting) {
        Say "Environment step $($s.id) needs a person; skipping it (the script checked the prerequisites itself)."
        $null = Invoke-Logged $nasaq @('env', 'skip', [string]$s.id, '--reason', 'exit run: prerequisites checked by scripts/exit-run')
        [void]$skipped.Add([string]$s.id)
        [void]$gates.Add("environment step $($s.id) skipped")
    }
}
$note = if ($skipped.Count) { "skipped: $($skipped -join ', ')" } else { 'ready' }
Add-Step 'Environment apply' $(if ($ready) { 'pass' } else { 'fail' }) ((Get-Date) - $t0).TotalSeconds $note
if (-not $ready) { Stop-Here }

# What the stages wrote is committed before the run, as the CLI walkthrough does.
$null = & git add -A
$null = & git commit -q -m 'chore: NASAQ plan, assignment and environment'
$null = Invoke-Logged $nasaq @('run', '--dry-run')

$t0 = Get-Date
$null = Invoke-Logged $nasaq @('run')
$resumes = 0
$status = ''
$r = $null
:runloop for ($i = 0; $i -lt 40; $i++) {
    $r = Get-Json $nasaq @('run', 'status', '--json')
    if (-not $r) { break }
    $status = [string]$r.status
    switch ($status) {
        'done' { break runloop }
        'waiting' {
            if ($r.wait -eq 'next_day') { break runloop }
            $w = @($r.waiting)[0]
            if (-not $w) { $null = Invoke-Logged $nasaq @('run', 'resume'); continue runloop }
            [void]$gates.Add("brick $($w.brick) $($w.gate) gate approved")
            $null = Invoke-Logged $nasaq @('review', [string]$w.brick, '--approve', '--comment', 'approved by the exit-run script')
        }
        'paused' {
            $why = [string]$r.pause.reason
            if ($why -eq 'budget_100' -or $resumes -ge 2) {
                [void]$gates.Add("run stopped at its budget pause ($why)")
                $null = Invoke-Logged $nasaq @('run', 'budget', '--stop')
                break runloop
            }
            $resumes++
            [void]$gates.Add("run resumed after its pause ($why)")
            $null = Invoke-Logged $nasaq @('run', 'resume')
        }
        'running' { $null = Invoke-Logged $nasaq @('run', 'resume') }
        default { break runloop }
    }
}
if ($r) {
    $facts['Run'] = "$($r.id): $status, $(@($r.bricks | Where-Object { $_.state -eq 'done' }).Count)/$(@($r.bricks).Count) bricks done"
    $facts['Cost'] = "`$$(([double]$r.cost_usd).ToString('0.0000', [Globalization.CultureInfo]::InvariantCulture)) (run total: bricks, coordinator, planner)$(if ($r.unpriced) { '; some calls had no price' })"
    $models = @($r.bricks | ForEach-Object { $_.builder.model } | Where-Object { $_ } | Sort-Object -Unique)
    $reviewers = @($r.bricks | ForEach-Object { $_.verifier.model } | Where-Object { $_ } | Sort-Object -Unique)
    $facts['Models'] = "builders $($models -join ', '); reviewers $(if ($reviewers) { $reviewers -join ', ' } else { 'none' })"
}
Add-Step 'Run (Al-Munassiq, Al-Banna, Al-Mudaqqiq)' $(if ($status -eq 'done') { 'pass' } else { 'fail' }) ((Get-Date) - $t0).TotalSeconds "status: $status"
if ($status -ne 'done') { Stop-Here }

$t0 = Get-Date
$d = $null
for ($i = 0; $i -lt 20; $i++) {
    $r = Get-Json $nasaq @('run', 'status', '--json')
    $d = if ($r) { $r.delivery } else { $null }
    if ($d -and $d.status) { break }
    Start-Sleep -Milliseconds 500
}
if ($d -and $d.status -eq 'awaiting') {
    [void]$gates.Add('G4 delivered by a local merge')
    $null = Invoke-Logged $nasaq @('deliver', '--merge', '--comment', 'exit run')
    $r = Get-Json $nasaq @('run', 'status', '--json')
    $d = if ($r) { $r.delivery } else { $null }
}
$delivered = $d -and $d.status -eq 'delivered'
Add-Step 'G4 delivery (local merge)' $(if ($delivered) { 'pass' } else { 'fail' }) ((Get-Date) - $t0).TotalSeconds "delivery: $(if ($d) { "$($d.status) $($d.method)" } else { 'none' })"
$facts['Pipeline time'] = "$([math]::Round(((Get-Date) - $pipeStart).TotalMinutes, 1)) min (intake to delivery)"

# ---- 8. the outcome ----------------------------------------------------------------------------

$t0 = Get-Date
$null = Invoke-Logged $nasaq @('run', 'report')
$report = Get-ChildItem -Path (Join-Path $work '.nasaq') -Recurse -Filter 'report.md' -ErrorAction SilentlyContinue |
    Where-Object { $_.FullName -match '[\\/]runs[\\/]' } | Sort-Object LastWriteTime -Descending | Select-Object -First 1
Add-Step 'Run report' $(if ($report) { 'pass' } else { 'fail' }) ((Get-Date) - $t0).TotalSeconds $(if ($report) { $report.FullName.Substring($work.Length + 1).Replace('\', '/') } else { 'no report.md' })

$t0 = Get-Date
$answer = if ($report) { [System.IO.File]::ReadAllText($report.FullName) } else { '' }
$res = Invoke-HiddenChecks $answer
if (-not $res) {
    Add-Step 'Hidden checks on the delivered work' 'fail' ((Get-Date) - $t0).TotalSeconds 'check.py printed no JSON'
} else {
    $ok = ($res.Score -ge $PassScore) -and ($res.Critical.Count -eq 0)
    $why = "score $($res.Score)/100 (pass mark $PassScore)"
    if ($res.Critical.Count) { $why += "; CRITICAL: $($res.Critical -join ', ')" }
    if ($res.Failed.Count) { $why += "; failed: $($res.Failed -join ', ')" }
    Add-Step 'Hidden checks on the delivered work' $(if ($ok) { 'pass' } else { 'fail' }) ((Get-Date) - $t0).TotalSeconds $why
    $facts['Score'] = "$($res.Score)/100"
}

$t0 = Get-Date
$changed = New-Object System.Collections.ArrayList
foreach ($k in $watched.Keys) { if ((Get-TreeHash $k) -ne $watched[$k]) { [void]$changed.Add((Split-Path $k -Leaf)) } }
$checkoutAfter = (& git -C $root status --porcelain 2>$null | Out-String)
if ($checkoutAfter -ne $checkoutBefore) { [void]$changed.Add('the NASAQ checkout') }
$branch = (& git rev-parse --abbrev-ref HEAD 2>$null)
Add-Step 'Nothing outside the temp project changed' $(if ($changed.Count -eq 0) { 'pass' } else { 'fail' }) ((Get-Date) - $t0).TotalSeconds $(if ($changed.Count) { "changed: $($changed -join ', ')" } else { "watched folders and the checkout unchanged; project on $branch" })
Pop-Location

# ---- 9. optional checks ------------------------------------------------------------------------

if ($Desktop) {
    $t0 = Get-Date
    Push-Location (Join-Path $root 'apps\desktop')
    $code = Invoke-Logged 'flutter' @('build', 'windows', '--release')
    Pop-Location
    Add-Step 'Desktop app builds (flutter build windows, not started)' $(if ($code -eq 0) { 'pass' } else { 'fail' }) ((Get-Date) - $t0).TotalSeconds ''
}
if ($Container) {
    $t0 = Get-Date
    $p = Start-Process -FilePath 'powershell.exe' -ArgumentList @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', (Join-Path $root 'scripts\container-tests.ps1')) -NoNewWindow -Wait -PassThru -WorkingDirectory $root
    Add-Step 'Container tests (scripts\container-tests.ps1)' $(if ($p.ExitCode -eq 0) { 'pass' } else { 'fail' }) ((Get-Date) - $t0).TotalSeconds "exit $($p.ExitCode)"
}
if ($Benchmarks) {
    $t0 = Get-Date
    Push-Location $root
    $code = Invoke-Logged 'cargo' @('xtask', 'bench', 'run', '--agent', 'nasaq-pipeline', '--program', $nasaq, '--suite', 'b01,b02,b03,b04,b05', '--runs', '1', '--cap', $Budget.ToString('0.00', [Globalization.CultureInfo]::InvariantCulture))
    Pop-Location
    Add-Step 'Core benchmarks b01-b05 (cargo xtask bench, nasaq-pipeline)' $(if ($code -eq 0) { 'pass' } else { 'fail' }) ((Get-Date) - $t0).TotalSeconds 'scores in bench/results/history.jsonl'
}

Stop-Run $(if ($script:failed) { 1 } else { 0 })
