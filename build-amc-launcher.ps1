param(
    [switch]$Release,
    [switch]$Test
)

$ErrorActionPreference = 'Stop'

$xwin = Join-Path $env:LOCALAPPDATA 'cargo-xwin\xwin'
$bin = 'C:\Users\Haivq\AppData\Local\Programs\llvm-mingw\llvm-mingw-20261202-ucrt-x86_64\bin'

if (-not (Test-Path $xwin)) {
    throw "xwin SDK directory not found at $xwin"
}
if (-not (Test-Path $bin)) {
    throw "llvm-mingw toolchain bin not found at $bin"
}

$env:PATH = "$bin;$env:PATH"
$env:RUSTUP_TOOLCHAIN = 'stable-x86_64-pc-windows-msvc'
$env:SQLX_OFFLINE = 'true'
$env:RC_PATH = Join-Path $bin 'llvm-rc.exe'
$env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER = Join-Path $bin 'lld-link.exe'
$env:CC_x86_64_pc_windows_msvc = Join-Path $bin 'clang-cl.exe'
$env:CXX_x86_64_pc_windows_msvc = Join-Path $bin 'clang-cl.exe'
$env:AR_x86_64_pc_windows_msvc = Join-Path $bin 'llvm-lib.exe'
$env:INCLUDE = "$xwin\crt\include;$xwin\sdk\include\ucrt;$xwin\sdk\include\um;$xwin\sdk\include\shared;$xwin\sdk\include\winrt"
$env:LIB = "$xwin\crt\lib\x86_64;$xwin\sdk\lib\ucrt\x86_64;$xwin\sdk\lib\um\x86_64"
$env:CFLAGS_x86_64_pc_windows_msvc = "--target=x86_64-pc-windows-msvc -imsvc$xwin/crt/include -imsvc$xwin/sdk/include/ucrt -imsvc$xwin/sdk/include/um -imsvc$xwin/sdk/include/shared"
$env:CXXFLAGS_x86_64_pc_windows_msvc = $env:CFLAGS_x86_64_pc_windows_msvc
$env:RUSTFLAGS = "-C link-arg=/STACK:8388608 -C target-feature=+crt-static -C target-cpu=x86-64 -L native=$xwin\crt\lib\x86_64 -L native=$xwin\sdk\lib\ucrt\x86_64 -L native=$xwin\sdk\lib\um\x86_64"

Set-Location $PSScriptRoot

if ($Test) {
    cargo test --workspace --lib -j 4
    exit $LASTEXITCODE
}

$args = @('build', '-p', 'oneclient_app', '-j', '4')
if ($Release) {
    $args += '--release'
}

& cargo @args
exit $LASTEXITCODE
