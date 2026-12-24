# RA2 AI Online for Windows. Works in a clone, a source ZIP, and a player folder.
[CmdletBinding(DefaultParameterSetName='Local')]
param(
    [Parameter(Mandatory)]
    [ValidateSet('Codex','ClaudeCode','DeepSeek','Generic')]
    [string]$Client,
    [string]$ConfigPath,
    [ValidateSet('mcpServers','servers')]
    [string]$ConfigKey,
    [Parameter(ParameterSetName='GitHub',Mandatory)]
    [string]$Repository,
    [Parameter(ParameterSetName='Archive',Mandatory)]
    [string]$PlayerZip,
    [Parameter(ParameterSetName='Local')]
    [string]$PlayerDir,
    [string]$InstallRoot = (Join-Path $env:LOCALAPPDATA 'Programs\RA2 AI Online'),
    [ValidateSet('web','desktop','sdk')]
    [string]$DshProfile,
    [switch]$CheckOnly
)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
if ([Environment]::OSVersion.Platform -ne 'Win32NT' -or ![Environment]::Is64BitOperatingSystem) {
    throw 'Use this installer on a Windows x64 computer.'
}
if ($DshProfile -and $Client -ne 'DeepSeek') { throw '-DshProfile requires DeepSeek.' }
if (($ConfigPath -or $ConfigKey) -and $Client -ne 'Generic') {
    throw '-ConfigPath and -ConfigKey require -Client Generic.'
}
if ($ConfigPath) {
    $ConfigPath = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($ConfigPath)
}
$version = '1.0'
$folder = "RA2-AI-Online-$version-windows-x64"
$zipName = "RA2-AI-Online-$version-Windows-x64.zip"
$install = Join-Path ([IO.Path]::GetFullPath($InstallRoot)) $version
$exe = 'RA2 AI Online.exe'

function Test-PlayerFolder([string]$Location) {
    foreach ($file in @($exe,'runtime\python\python.exe','runtime\harness\server.py','runtime\harness\configure_mcp.py')) {
        if (!(Test-Path -LiteralPath (Join-Path $Location $file) -PathType Leaf)) { return $false }
    }
    return $true
}

function Get-ReleaseDigest([string]$Manifest) {
    $lines = Get-Content -LiteralPath $Manifest -Encoding UTF8
    $matchesFound = @($lines | Where-Object { $_ -match "^([a-f0-9]{64})\s+\*?$([regex]::Escape($zipName))$" })
    if ($matchesFound.Count -ne 1) { throw "Expected one SHA256SUMS.txt entry for $zipName." }
    return $matchesFound[0].Substring(0,64)
}

# Never replace a played folder. The temporary directory and destination
# share a volume so publishing a complete install is a single rename.
function Install-PlayerArchive {
    if (Test-Path -LiteralPath $install) {
        throw "The destination exists. Use -PlayerDir for a complete installation or another -InstallRoot."
    }
    $parent = Split-Path -Parent $install
    [void][IO.Directory]::CreateDirectory($parent)
    $work = Join-Path $parent ('.setup-' + [guid]::NewGuid().ToString('N'))
    [void][IO.Directory]::CreateDirectory($work)
    try {
        if ($PlayerZip) {
            $archive = (Resolve-Path -LiteralPath $PlayerZip).Path
            $manifest = Join-Path (Split-Path -Parent $archive) 'SHA256SUMS.txt'
        } else {
            $repo = $Repository.TrimEnd('/') -replace '\.git$',''
            if ($repo -notmatch '^https://github\.com/[\w.-]+/[\w.-]+$') {
                throw 'Supply the HTTPS GitHub repository URL or use -PlayerZip with SHA256SUMS.txt.'
            }
            $base = "$repo/releases/latest/download"
            $archive = Join-Path $work $zipName
            $manifest = Join-Path $work 'SHA256SUMS.txt'
            Invoke-WebRequest -UseBasicParsing -Uri "$base/SHA256SUMS.txt" -OutFile $manifest
            Invoke-WebRequest -UseBasicParsing -Uri "$base/$zipName" -OutFile $archive
        }
        $expected = Get-ReleaseDigest $manifest
        if ((Get-FileHash -Algorithm SHA256 -LiteralPath $archive).Hash -ne $expected) {
            throw 'Player ZIP checksum mismatch. No game or MCP configuration has been installed.'
        }
        Add-Type -AssemblyName System.IO.Compression.FileSystem
        $extracted = Join-Path $work 'unpacked'
        [IO.Compression.ZipFile]::ExtractToDirectory($archive,$extracted)
        $package = Join-Path $extracted $folder
        if (!(Test-PlayerFolder $package)) { throw 'Missing player files in release ZIP.' }
        [IO.Directory]::Move($package,$install)
    } finally {
        $actual = [IO.Path]::GetFullPath($work)
        if ((Split-Path -Parent $actual) -eq $parent -and (Split-Path -Leaf $actual) -match '^\.setup-[0-9a-f]{32}$') {
            Remove-Item -LiteralPath $actual -Recurse -Force
        }
    }
}

if (!$PlayerDir) {
    if (!$PlayerZip -and !$Repository) {
        foreach ($candidate in @($PSScriptRoot, (Join-Path $PSScriptRoot "dist\$folder"), (Join-Path $PSScriptRoot $folder))) {
            if (Test-PlayerFolder $candidate) { $PlayerDir = $candidate; break }
        }
    }
    if (!$PlayerDir -and (Test-PlayerFolder $install)) { $PlayerDir = $install }
}
if (!$PlayerDir) {
    if ($CheckOnly) { throw 'No existing player folder. Install first or specify -PlayerDir.' }
    if (!$Repository -and !$PlayerZip) {
        if (Test-Path -LiteralPath (Join-Path $PSScriptRoot $zipName)) {
            $PlayerZip = Join-Path $PSScriptRoot $zipName
        } elseif ((Test-Path -LiteralPath (Join-Path $PSScriptRoot '.git')) -and (Get-Command git -ErrorAction SilentlyContinue)) {
            $Repository = git -C $PSScriptRoot remote get-url origin
            $Repository = $Repository -replace '^git@github\.com:', 'https://github.com/'
        }
        if (!$Repository -and !$PlayerZip) { throw 'Specify -Repository, -PlayerZip or -PlayerDir.' }
    }
    Install-PlayerArchive
    $PlayerDir = $install
}
$PlayerDir = (Resolve-Path -LiteralPath $PlayerDir).Path
if (!(Test-PlayerFolder $PlayerDir)) { throw "Incomplete player folder: $PlayerDir" }
$python = Join-Path $PlayerDir 'runtime\python\python.exe'
$setup = Join-Path $PlayerDir 'runtime\harness\configure_mcp.py'
$options = @('--client', $Client.ToLowerInvariant())
if ($CheckOnly) { $options += '--check-only' }
if ($DshProfile) { $options += @('--profile',$DshProfile.ToLowerInvariant()) }
if ($ConfigPath) { $options += @('--config-path',$ConfigPath) }
if ($ConfigKey -eq 'servers') { $options += @('--config-key','servers') }
if ($ConfigKey -eq 'mcpServers') { $options += @('--config-key','mcpServers') }
& $python -B -X utf8 $setup @options
if ($LASTEXITCODE -ne 0) { throw 'MCP setup did not finish. See the diagnostic above.' }
if ($Client -ne 'Generic' -or $ConfigPath -or $CheckOnly) {
    Write-Output (Join-Path $PlayerDir $exe)
}
