# App Windows (C# + WinUI 3, backend Rust).
# Dùng: .\scripts\windows.ps1 [run|dev|build|publish|test|clean] [-Arch x64|arm64]
#   run      Build bản Release rồi mở app                          (mặc định)
#   dev      Build bản Debug rồi chạy, giữ cửa sổ PowerShell để xem lỗi
#   build    Build bản Release vào windows\JarvisTerminal\bin\
#   publish  Đóng gói thư mục chạy được (không cần cài gì thêm) vào dist\windows-<arch>\
#   test     Chạy test của backend
#   clean    Xoá bin\, obj\ và target\
# Cần: Rust (https://rustup.rs) với Visual Studio Build Tools (C++), .NET 8 SDK.
# Nếu Windows chặn chạy script: dùng scripts\windows.cmd, hoặc
#   powershell -ExecutionPolicy Bypass -File scripts\windows.ps1
param(
    [ValidateSet("run", "dev", "build", "publish", "test", "clean")]
    [string]$Command = "run",
    [ValidateSet("x64", "arm64")]
    [string]$Arch = $(if ($env:PROCESSOR_ARCHITECTURE -eq "ARM64") { "arm64" } else { "x64" })
)
$ErrorActionPreference = "Stop"
$Root = Resolve-Path (Join-Path $PSScriptRoot "..")
Set-Location $Root
$Project = "windows\JarvisTerminal\JarvisTerminal.csproj"
$Platform = if ($Arch -eq "arm64") { "ARM64" } else { "x64" }
$Rid = "win-$Arch"
$Triple = if ($Arch -eq "arm64") { "aarch64-pc-windows-msvc" } else { "x86_64-pc-windows-msvc" }

function Need($exe, $hint) {
    if (-not (Get-Command $exe -ErrorAction SilentlyContinue)) { Write-Host "Chưa có $exe. $hint" -ForegroundColor Red; exit 1 }
}

function Check-Tools {
    Need "cargo" "Cài Rust: https://rustup.rs (chọn Visual Studio Build Tools khi được hỏi)."
    Need "dotnet" "Cài .NET 8 SDK: winget install Microsoft.DotNet.SDK.8"
    if (-not ((& rustup target list --installed) -contains $Triple)) { & rustup target add $Triple }
}

function Run-Checked([scriptblock]$cmd) {
    & $cmd
    if ($LASTEXITCODE -ne 0) { Write-Host "Lỗi (mã $LASTEXITCODE)." -ForegroundColor Red; exit $LASTEXITCODE }
}

function Build-Backend {
    Run-Checked { cargo build -p jarvis-backend --release --target $Triple }
}

function Build-App($config) {
    Check-Tools
    Build-Backend
    Run-Checked { dotnet build $Project -c $config -p:Platform=$Platform -r $Rid -p:SkipRust=true }
}

function Exe-Path($config) {
    $exe = Get-ChildItem -Path "windows\JarvisTerminal\bin\$Platform\$config" -Recurse -Filter "JarvisTerminal.exe" -ErrorAction SilentlyContinue |
        Sort-Object LastWriteTime -Descending | Select-Object -First 1
    if (-not $exe) { Write-Host "Không thấy JarvisTerminal.exe sau khi build." -ForegroundColor Red; exit 1 }
    $exe.FullName
}

function Stop-Running { Get-Process JarvisTerminal -ErrorAction SilentlyContinue | Stop-Process -Force }

switch ($Command) {
    "run" {
        Build-App "Release"
        Stop-Running
        $exe = Exe-Path "Release"
        Start-Process $exe
        Write-Host "Đã mở $exe"
    }
    "dev" {
        Build-App "Debug"
        Stop-Running
        & (Exe-Path "Debug")
    }
    "build" { Build-App "Release" }
    "publish" {
        Check-Tools
        Build-Backend
        $out = Join-Path $Root "dist\windows-$Arch"
        Run-Checked { dotnet publish $Project -c Release -p:Platform=$Platform -r $Rid -p:SkipRust=true -o $out }
        Write-Host "Xong: $out\JarvisTerminal.exe (chép cả thư mục này sang máy khác là chạy được)."
    }
    "test" {
        Need "cargo" "Cài Rust: https://rustup.rs"
        Run-Checked { cargo test -p jarvis-backend -- --test-threads=1 }
    }
    "clean" {
        Remove-Item -Recurse -Force -ErrorAction SilentlyContinue "windows\JarvisTerminal\bin", "windows\JarvisTerminal\obj", "dist"
        if (Get-Command cargo -ErrorAction SilentlyContinue) { cargo clean }
    }
}
