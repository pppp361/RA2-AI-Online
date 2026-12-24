# Windows x64 developer build. Never called when a player opens the game.
[CmdletBinding()]
param(
    [string]$PythonZip,
    [string]$OutDir,
    [ValidateSet("fast", "release")][string]$Profile = "release"
)

$ErrorActionPreference = "Stop"
Set-StrictMode -Version Latest
$root = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot "..\..")).Path
if (-not $OutDir) { $OutDir = Join-Path $root "dist\RA2-AI-Online-1.0-windows-x64" }
$OutDir = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($OutDir)
if (Test-Path -LiteralPath $OutDir) { throw "Choose a new output folder with -OutDir. Already exists: $OutDir" }
if ($PythonZip) { $PythonZip = (Resolve-Path -LiteralPath $PythonZip).Path }
if ($env:CARGO_TARGET_DIR) { throw "Unset CARGO_TARGET_DIR to isolate this build." }
$oldFlags = $env:CARGO_ENCODED_RUSTFLAGS
$oldCommit = $env:VERA20K_COMMIT
$oldEncoding = $env:PYTHONUTF8
Push-Location -LiteralPath $root
try {
    $env:PYTHONUTF8 = "1"
    $env:VERA20K_COMMIT = $null
    $flags = @()
    if ($oldFlags) { $flags += $oldFlags }
    elseif ($env:RUSTFLAGS) { $flags += $env:RUSTFLAGS.Split(" ", [StringSplitOptions]::RemoveEmptyEntries) }
    $flags += "--remap-path-prefix=$root=/src"
    if ($env:CARGO_HOME) { $flags += "--remap-path-prefix=$env:CARGO_HOME=/cargo" }
    if ($env:USERPROFILE) { $flags += "--remap-path-prefix=$env:USERPROFILE=/builder" }
    $env:CARGO_ENCODED_RUSTFLAGS = $flags -join [char]31

    $build = @("build", "--locked", "--profile", $Profile, "-p", "vera20k", "--bin", "vera20k")
    if (Test-Path -LiteralPath (Join-Path $root ".git")) {
        python -B -m tools.cargo_run -- @build
        if ($LASTEXITCODE -ne 0) { throw "Client build failed." }
        $exe = python -B -m tools.cargo_run --resolve vera20k --profile $Profile
        if ($LASTEXITCODE -ne 0 -or !$exe) { throw "Cannot resolve game executable." }
    } else {
        # A downloaded source archive has no commit or Git worktree for the runner.
        $target = Join-Path $root "target\archive"
        cargo @build --target-dir $target
        if ($LASTEXITCODE -ne 0) { throw "Source archive build failed." }
        $exe = Join-Path $target "$Profile\vera20k.exe"
    }
    $source = (Resolve-Path -LiteralPath $exe).Path
    $devBin = Join-Path $root "target\harness\bin\1.0"
    $null = New-Item -ItemType Directory -Path $devBin -Force
    Copy-Item -LiteralPath $source -Destination (Join-Path $devBin "vera20k.exe") -Force
    $options = @("--exe", $source, "--out", $OutDir)
    if ($PythonZip) { $options += @("--python-zip", $PythonZip) }
    python -B (Join-Path $root "packaging\windows\package.py") @options
    if ($LASTEXITCODE -ne 0) { throw "Packaging failed." }
}
finally {
    $env:CARGO_ENCODED_RUSTFLAGS = $oldFlags
    $env:VERA20K_COMMIT = $oldCommit
    $env:PYTHONUTF8 = $oldEncoding
    Pop-Location
}
