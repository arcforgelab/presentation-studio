# Development launcher; requires a matching native GStreamer runtime/development install.
$ErrorActionPreference = 'Stop'
$presenterRoot = $PSScriptRoot
$presenterTarget = $env:CARGO_TARGET_DIR
if ([string]::IsNullOrEmpty($presenterTarget)) {
    $presenterTarget = Join-Path $presenterRoot 'target'
} elseif (-not [System.IO.Path]::IsPathRooted($presenterTarget)) {
    $presenterTarget = Join-Path $presenterRoot $presenterTarget
}
$presenterProfile = $env:PRESENTER_PROFILE
if ([string]::IsNullOrEmpty($presenterProfile)) { $presenterProfile = 'debug' }
if ($presenterProfile -notin @('debug', 'release')) {
    throw 'PRESENTER_PROFILE must be debug or release.'
}
$presenterBinaryDir = Join-Path $presenterTarget $presenterProfile
$presenterNames = @('presenter.exe', 'presenter-runtime.exe', 'presenter-media-worker.exe')
$presenterMissing = $false
foreach ($presenterName in $presenterNames) {
    if (-not (Test-Path -LiteralPath (Join-Path $presenterBinaryDir $presenterName) -PathType Leaf)) {
        $presenterMissing = $true
    }
}
Push-Location -LiteralPath $presenterRoot
try {
    if ($presenterMissing -or $env:PRESENTER_REBUILD -eq '1') {
        if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
            throw 'Rust/Cargo is required to build missing binaries. See packaging/README.md.'
        }
        $presenterBuildArguments = @('build', '--locked', '--workspace', '--bins')
        if ($presenterProfile -eq 'release') { $presenterBuildArguments += '--release' }
        & cargo @presenterBuildArguments
        if ($LASTEXITCODE -ne 0) { throw "Build failed with exit code $LASTEXITCODE." }
    }
    foreach ($presenterName in $presenterNames) {
        if (-not (Test-Path -LiteralPath (Join-Path $presenterBinaryDir $presenterName) -PathType Leaf)) {
            throw "Missing executable: $presenterName"
        }
    }
    & (Join-Path $presenterBinaryDir 'presenter.exe') @args
    $presenterExitCode = $LASTEXITCODE
} finally {
    Pop-Location
}
exit $presenterExitCode
