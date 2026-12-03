param(
    [switch]$DesktopSmoke,
    [switch]$InnoSetup,
    [string]$SigningThumbprint,
    [string]$TimestampUrl
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Set-Location -LiteralPath $root

if ($SigningThumbprint -and -not $TimestampUrl) {
    throw 'Signing requires an RFC 3161 timestamp URL.'
}
if ($SigningThumbprint) { $signTool = (Get-Command signtool.exe).Source }

function Invoke-Checked([string]$executable, [string[]]$arguments) {
    # Redirect stderr into the success stream so a warning does not abort the
    # script under `$ErrorActionPreference = 'Stop'`.
    & $executable @arguments | Out-Host
    if ($LASTEXITCODE -ne 0) {
        throw "Command failed with exit code $LASTEXITCODE`: $executable $($arguments -join ' ')"
    }
}

function Invoke-GuiCheck([string]$executable, [string]$argument) {
    # Windows GUI executables do not reliably wait or retain a PowerShell pipe.
    # Capture redirected streams from the process and wait for its exit code.
    $start = [Diagnostics.ProcessStartInfo]::new($executable, $argument)
    $start.UseShellExecute = $false
    $start.RedirectStandardOutput = $true
    $start.RedirectStandardError = $true
    $process = [Diagnostics.Process]::Start($start)
    try {
        $stdout = $process.StandardOutput.ReadToEndAsync()
        $stderr = $process.StandardError.ReadToEndAsync()
        if (-not $process.WaitForExit(60000)) {
            $process.Kill()
            throw "Check timed out: $executable $argument"
        }
        $errors = $stderr.GetAwaiter().GetResult()
        if ($errors) { Write-Host $errors }
        $output = $stdout.GetAwaiter().GetResult().Trim()
        if ($process.ExitCode -ne 0) {
            throw "Check failed with exit code $($process.ExitCode): $executable $argument`n$output"
        }
        $output
    } finally {
        $process.Dispose()
    }
}

function Sign-ReleaseFile([string]$path) {
    if ($SigningThumbprint) {
        Invoke-Checked $signTool @('sign', '/sha1', $SigningThumbprint, '/fd', 'SHA256',
            '/tr', $TimestampUrl, '/td', 'SHA256', $path)
        Invoke-Checked $signTool @('verify', '/pa', '/v', $path)
    }
}

# 1. Test + build the Rust release.
Invoke-Checked 'cargo' @('test', '--locked', '--manifest-path', 'native/rust/Cargo.toml', '--workspace')
Invoke-Checked 'cargo' @('test', '--locked', '--manifest-path', 'kitten-search-rs/Cargo.toml')
Invoke-Checked 'cargo' @('build', '--release', '--locked', '--manifest-path',
    'native/rust/kitten-shell/Cargo.toml', '--bin', 'open-kitten')

$releaseBin = Join-Path $root 'native/rust/target/release'
$versionOutput = Invoke-GuiCheck (Join-Path $releaseBin 'open-kitten.exe') '--version'
if ($versionOutput -notmatch '^Open Kitten (\d+\.\d+\.\d+)$') {
    throw 'Could not determine the browser release version.'
}
$version = $Matches[1]

# 2. Stage a portable layout into dist/OpenKitten.
$output = Join-Path $root 'dist/OpenKitten'
New-Item -ItemType Directory -Path $output -Force | Out-Null
Copy-Item -LiteralPath (Join-Path $releaseBin 'open-kitten.exe') `
    -Destination (Join-Path $output 'OpenKitten.exe')
Copy-Item -LiteralPath (Join-Path $releaseBin 'WebView2Loader.dll') `
    -Destination (Join-Path $output 'WebView2Loader.dll')
$browser = Join-Path $output 'OpenKitten.exe'
Sign-ReleaseFile $browser
$previousPayload = $env:OPEN_KITTEN_SETUP_BROWSER
try {
    $env:OPEN_KITTEN_SETUP_BROWSER = $browser
    Invoke-Checked 'cargo' @('build', '--release', '--locked', '--manifest-path',
        'native/rust/Cargo.toml', '-p', 'kitten-setup')
} finally {
    $env:OPEN_KITTEN_SETUP_BROWSER = $previousPayload
}
Invoke-GuiCheck (Join-Path $releaseBin 'kitten-setup.exe') '--check' | Out-Host

# 3. Packaged self-tests (run directly: a hidden WebView2 window never fires
#    NavigationCompleted, so Start-Process -WindowStyle Hidden would hang).
#    Point the data directory at the workspace so the sandbox permits writes.
Invoke-GuiCheck $browser '--self-test' | Out-Host
if ($DesktopSmoke) {
    $scratch = Join-Path ([IO.Path]::GetTempPath()) "open-kitten-smoke-$([guid]::NewGuid())"
    $previousData = $env:OPEN_KITTEN_DATA_DIR
    try {
        $env:OPEN_KITTEN_DATA_DIR = $scratch
        Invoke-GuiCheck $browser '--ui-smoke-test' | Out-Host
        Invoke-GuiCheck $browser '--private-smoke-test' | Out-Host
    } finally {
        $env:OPEN_KITTEN_DATA_DIR = $previousData
        # WebView2 children may retain profile files briefly after the shell exits.
        for ($attempt = 0; $attempt -lt 8 -and (Test-Path -LiteralPath $scratch); $attempt++) {
            try {
                Remove-Item -LiteralPath $scratch -Recurse -Force -ErrorAction Stop
            } catch {
                if ($attempt -eq 7) {
                    Write-Warning "WebView2 still holds the temporary smoke profile at $scratch"
                } else {
                    Start-Sleep -Milliseconds 250
                }
            }
        }
    }
}

# 5. SHA-256 manifest for the staged files.
$manifest = Join-Path $output 'SHA256SUMS.txt'
$portableFiles = @($browser, (Join-Path $output 'WebView2Loader.dll'),
    (Join-Path $root 'LICENSE'), (Join-Path $root 'THIRD_PARTY_NOTICES.md'))
$lines = Get-Item -LiteralPath $portableFiles |
    Sort-Object Name |
    ForEach-Object {
        $hash = (Get-FileHash -Algorithm SHA256 -LiteralPath $_.FullName).Hash.ToLowerInvariant()
        "$hash  $($_.Name)"
    }
[IO.File]::WriteAllLines($manifest, $lines, [Text.UTF8Encoding]::new($false))

# 5. Portable ZIP.
$releaseDirectory = Join-Path $root 'release'
New-Item -ItemType Directory -Path $releaseDirectory -Force | Out-Null
$portable = Join-Path $releaseDirectory "OpenKitten-$version-portable.zip"
Compress-Archive -LiteralPath ($portableFiles + $manifest) -DestinationPath $portable `
    -CompressionLevel Optimal -Force

# 5b. Rust installer: a single executable with the payload embedded.
$setup = Join-Path $releaseDirectory "OpenKitten-$version-setup.exe"
Copy-Item -LiteralPath (Join-Path $releaseBin 'kitten-setup.exe') `
    -Destination $setup -Force
Sign-ReleaseFile $setup

# 6. Optional Inno Setup installer.
if ($InnoSetup) {
    [string[]]$isccCandidates = @(
        (Get-Command iscc -ErrorAction SilentlyContinue | Select-Object -ExpandProperty Source),
        (Join-Path $env:LOCALAPPDATA 'Programs\Inno Setup 6\ISCC.exe'),
        (Join-Path ${env:ProgramFiles(x86)} 'Inno Setup 6\ISCC.exe')
    ) | Where-Object { $_ -and (Test-Path -LiteralPath $_) }
    if (-not $isccCandidates) {
        throw 'Inno Setup 6 was requested but could not be found.'
    }
    Invoke-Checked $isccCandidates[0] @('/DRustPayload', "/DPackageVersion=$version",
        "/FOpenKitten-$version-inno-setup", 'packaging\installer.iss')
    Sign-ReleaseFile (Join-Path $releaseDirectory "OpenKitten-$version-inno-setup.exe")
}

# 7. Release manifest.
$releaseManifest = Join-Path $releaseDirectory 'SHA256SUMS.txt'
$releaseLines = Get-ChildItem -LiteralPath $releaseDirectory -File |
    Where-Object { $_.Name -ne 'SHA256SUMS.txt' } |
    Sort-Object Name |
    ForEach-Object {
        $hash = (Get-FileHash -Algorithm SHA256 -LiteralPath $_.FullName).Hash.ToLowerInvariant()
        "$hash  $($_.Name)"
    }
[IO.File]::WriteAllLines($releaseManifest, $releaseLines, [Text.UTF8Encoding]::new($false))

Write-Host "Rust build complete: $output"
