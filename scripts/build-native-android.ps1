param(
    [string]$NdkHome = $env:ANDROID_NDK_HOME
)
$ErrorActionPreference = 'Stop'
$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
$env:RUST_MIN_STACK = "16777216"
if (-not $NdkHome) {
    $NdkHome = "C:\Users\amano\AppData\Local\Android\Sdk\ndk\26.1.10909125"
}
$env:ANDROID_NDK_HOME = $NdkHome

$root = Split-Path -Parent $PSScriptRoot
Push-Location "$root\rust"
try {
    # 1. Host release library (for JVM androidHostTest)
    cargo build --release -p doc-engine-ffi
    if ($LASTEXITCODE -ne 0) { throw "Host build failed" }

    # 2. Android JNI libraries (arm64-v8a, x86_64) rebuilt with minimal std & panic=immediate-abort
    cargo +nightly ndk -t arm64-v8a -t x86_64 -P 29 -o "$root\src\androidMain\jniLibs" build --release -p doc-engine-ffi -Z build-std=std,panic_abort -Z build-std-features=optimize_for_size
    if ($LASTEXITCODE -ne 0) { throw "Android NDK build failed" }
} finally {
    Pop-Location
}
Write-Host "Native libraries built successfully."
