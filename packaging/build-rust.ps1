$ErrorActionPreference = 'Continue'
$root = Split-Path -Parent $PSScriptRoot
Set-Location -LiteralPath $root

$version = '2.0.0'

function Invoke-Checked([string]$executable, [string[]]$arguments) {
    # Redirect stderr into the success stream so a warning does not abort the
    # script under `$ErrorActionPreference = 'Stop'`.
    & $executable @arguments 2>&1 | Out-Host
    if ($LASTEXITCODE -ne 0) {
        throw "Command failed with exit code $LASTEXITCODE`: $executable $($arguments -join ' ')"
    }
}

# 1. Test + build the Rust release.
Invoke-Checked 'cargo' @('test', '--manifest-path', 'native/rust/Cargo.toml', '--workspace')
Invoke-Checked 'cargo' @('build', '--release', '--manifest-path',
    'native/rust/kitten-shell/Cargo.toml', '--bin', 'open-kitten')

# 1b. The installer, built after the browser so it can embed the release
#     payload. It needs no external tool.
Invoke-Checked 'cargo' @('build', '--release', '--manifest-path',
    'native/rust/Cargo.toml', '-p', 'kitten-setup')

$releaseBin = Join-Path $root 'native/rust/target/release'

# 2. Stage a portable layout into dist/OpenKitten.
$output = Join-Path $root 'dist/OpenKitten'
Remove-Item -LiteralPath $output -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Path $output -Force | Out-Null
Copy-Item -LiteralPath (Join-Path $releaseBin 'open-kitten.exe') `
    -Destination (Join-Path $output 'OpenKitten.exe')
Copy-Item -LiteralPath (Join-Path $releaseBin 'WebView2Loader.dll') `
    -Destination (Join-Path $output 'WebView2Loader.dll')

# 3. Packaged self-tests (run directly: a hidden WebView2 window never fires
#    NavigationCompleted, so Start-Process -WindowStyle Hidden would hang).
#    Point the data directory at the workspace so the sandbox permits writes.
$smokeDataDir = Join-Path $root 'target/smoke-data'
$tests = @('--self-test', '--ui-smoke-test', '--private-smoke-test')
foreach ($flag in $tests) {
    $env:OPEN_KITTEN_DATA_DIR = $smokeDataDir
    & (Join-Path $output 'OpenKitten.exe') $flag 2>&1 | Out-Null
    if ($LASTEXITCODE -ne 0) {
        throw "Packaged Open Kitten test '$flag' failed with exit code $LASTEXITCODE."
    }
}
Remove-Item -LiteralPath $smokeDataDir -Recurse -Force -ErrorAction SilentlyContinue
Remove-Item Env:OPEN_KITTEN_DATA_DIR -ErrorAction SilentlyContinue

# 4. Defensive: drop any WebView2 profile data created beside the exe by an
#    earlier run (the current build redirects it via WEBVIEW2_USER_DATA_FOLDER).
Get-ChildItem -LiteralPath $output -Directory -Filter '*.WebView2' -ErrorAction SilentlyContinue |
    Remove-Item -Recurse -Force -ErrorAction SilentlyContinue

# 5. SHA-256 manifest for the staged files.
$manifest = Join-Path $output 'SHA256SUMS.txt'
$lines = Get-ChildItem -LiteralPath $output -File |
    Where-Object { $_.Name -ne 'SHA256SUMS.txt' } |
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
Compress-Archive -Path (Join-Path $output '*') -DestinationPath $portable `
    -CompressionLevel Optimal -Force

# 5b. Rust installer: a single executable with the payload embedded.
$setup = Join-Path $releaseDirectory "OpenKitten-$version-setup.exe"
Copy-Item -LiteralPath (Join-Path $releaseBin 'kitten-setup.exe') `
    -Destination $setup -Force

# 6. Optional Inno Setup installer.
[string[]]$isccCandidates = @(
    (Get-Command iscc -ErrorAction SilentlyContinue | Select-Object -ExpandProperty Source),
    (Join-Path $env:LOCALAPPDATA 'Programs\Inno Setup 6\ISCC.exe'),
    (Join-Path ${env:ProgramFiles(x86)} 'Inno Setup 6\ISCC.exe')
) | Where-Object { $_ -and (Test-Path -LiteralPath $_) }
if (-not $isccCandidates) {
    Write-Warning 'Inno Setup 6 not found: skipped the optional .iss installer. The Rust setup needs no external tool.'
} else {
    Invoke-Checked $isccCandidates[0] @('packaging\installer.iss')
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
