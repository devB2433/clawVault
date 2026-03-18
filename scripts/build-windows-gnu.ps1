# 在 Windows 上使用 GNU 工具链编译（无需 Visual Studio link.exe）
# 用法: .\scripts\build-windows-gnu.ps1
# 会先设置 rustup default 为 GNU，再编译 daemon 与 resolver。

$ErrorActionPreference = "Stop"
$Root = Split-Path -Parent $PSScriptRoot
if (-not (Test-Path (Join-Path $Root "daemon" "Cargo.toml"))) {
    $Root = $PSScriptRoot
}
if (-not (Test-Path (Join-Path $Root "daemon" "Cargo.toml"))) {
    throw "Cannot find blingsec-vault root (daemon/Cargo.toml)"
}

Write-Host "Setting default toolchain to GNU (avoids link.exe)..." -ForegroundColor Cyan
rustup default stable-x86_64-pc-windows-gnu
if ($LASTEXITCODE -ne 0) { exit 1 }

Write-Host "Building daemon..." -ForegroundColor Cyan
Push-Location (Join-Path $Root "daemon")
cargo build --release
if ($LASTEXITCODE -ne 0) { Pop-Location; exit 1 }
Pop-Location

Write-Host "Building resolver..." -ForegroundColor Cyan
Push-Location (Join-Path $Root "resolver")
cargo build --release
if ($LASTEXITCODE -ne 0) { Pop-Location; exit 1 }
Pop-Location

$OutDir = "target\release"
Write-Host "Done. Binaries:" -ForegroundColor Green
Write-Host "  daemon:   $Root\daemon\$OutDir\blingsec-daemon.exe"
Write-Host "  resolver: $Root\resolver\$OutDir\blingsec-resolver.exe"
