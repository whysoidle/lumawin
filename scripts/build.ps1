# One-command Windows 11 release build & ZIP packager for LumaWin
param(
    [ValidateSet("x64", "arm64")]
    [string]$Arch = "x64"
)

$ErrorActionPreference = "Stop"
$Root = Split-Path -Parent $PSScriptRoot
Push-Location $Root

try {
    $Target = if ($Arch -eq "arm64") { "aarch64-pc-windows-msvc" } else { "x86_64-pc-windows-msvc" }
    $Metadata = cargo metadata --format-version 1 --no-deps --locked
    if ($LASTEXITCODE -ne 0) { throw "cargo metadata failed ($LASTEXITCODE)" }
    $Project = $Metadata | ConvertFrom-Json
    $Version = ($Project.packages | Where-Object { $_.name -eq "lumawin" }).version
    if (-not $Version) { throw "Cannot find lumawin package version" }
    $BuildNum = (Get-Content "BUILD" -Raw).Trim()

    Write-Host "==> Building LumaWin v$Version (build $BuildNum) for $Target..." -ForegroundColor Cyan
    cargo test --locked
    if ($LASTEXITCODE -ne 0) { throw "cargo test failed ($LASTEXITCODE)" }
    cargo clippy --locked --target $Target --all-targets -- -D warnings
    if ($LASTEXITCODE -ne 0) { throw "cargo clippy failed ($LASTEXITCODE)" }
    cargo build --locked --release --target $Target
    if ($LASTEXITCODE -ne 0) { throw "cargo build failed ($LASTEXITCODE)" }

    $DistDir = Join-Path $Root "dist"
    New-Item -ItemType Directory -Force -Path $DistDir | Out-Null

    $TargetDir = $Project.target_directory
    $SrcExe = Join-Path $TargetDir "$Target\release\lumawin.exe"
    & (Join-Path $PSScriptRoot "verify-pe.ps1") -Exe $SrcExe -Arch $Arch -Version $Version
    $DstExe = Join-Path $DistDir "LumaWin.exe"
    Copy-Item -Force $SrcExe $DstExe

    $ZipName = "LumaWin-$Version-windows-$Arch.zip"
    $ZipPath = Join-Path $DistDir $ZipName
    Compress-Archive -Force -LiteralPath $DstExe, (Join-Path $Root "README.md") -DestinationPath $ZipPath

    $SizeKB = [math]::Round((Get-Item $DstExe).Length / 1KB, 1)
    Write-Host "==> Done! $DstExe ($SizeKB KB) -> $ZipPath" -ForegroundColor Green
} finally {
    Pop-Location
}
