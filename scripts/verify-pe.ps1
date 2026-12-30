# Validate binaries without executing them, including ARM64 on x64 hosts.
param(
    [Parameter(Mandatory)][string]$Exe,
    [Parameter(Mandatory)][ValidateSet("x64", "arm64")][string]$Arch,
    [Parameter(Mandatory)][string]$Version
)
$ErrorActionPreference = "Stop"
$File = (Resolve-Path -LiteralPath $Exe).Path
$BuildNum = (Get-Content (Join-Path $PSScriptRoot "..\BUILD") -Raw).Trim()
$Info = [System.Diagnostics.FileVersionInfo]::GetVersionInfo($File)
if ($Info.FileVersion -ne "$Version.$BuildNum" -or $Info.ProductVersion -ne $Version) {
    throw "Invalid VERSIONINFO in $File ($($Info.FileVersion), $($Info.ProductVersion))"
}
$Expected = if ($Arch -eq "arm64") { 0xAA64 } else { 0x8664 }
$Reader = [System.IO.BinaryReader]::new([System.IO.File]::OpenRead($File))
try {
    $Reader.BaseStream.Position = 0x3c
    $Offset = $Reader.ReadUInt32()
    $Reader.BaseStream.Position = $Offset
    if ($Reader.ReadUInt32() -ne 0x4550 -or $Reader.ReadUInt16() -ne $Expected) {
        throw "Expected a Windows $Arch PE image in $File"
    }
    $Reader.BaseStream.Position = $Offset + 24
    if ($Reader.ReadUInt16() -ne 0x20b) { throw "Expected PE32+ in $File" }
    $Reader.BaseStream.Position = $Offset + 24 + 68
    if ($Reader.ReadUInt16() -ne 2) { throw "Expected Windows GUI subsystem in $File" }
} finally {
    $Reader.Dispose()
}
