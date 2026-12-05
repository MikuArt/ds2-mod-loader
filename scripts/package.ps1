# Builds the DLL and the app, runs the tests, then creates dist\DS2ModLoader-<version>.zip
# (the file to upload to GitHub Releases and Nexus Mods).
$ErrorActionPreference = "Stop"
$root = Split-Path $PSScriptRoot -Parent
Set-Location $root

function Invoke-Checked([string] $exe, [string[]] $arguments) {
    & $exe @arguments
    if ($LASTEXITCODE -ne 0) { throw "$exe $arguments failed ($LASTEXITCODE)" }
}

Invoke-Checked cargo @("build", "--release", "-p", "d3d9-proxy", "--target", "i686-pc-windows-msvc")
Invoke-Checked cargo @("build", "--release", "-p", "dsmod-launcher")
Invoke-Checked cargo @("test", "--release", "--quiet")

$version = (Get-Content "crates\launcher\tauri.conf.json" -Raw | ConvertFrom-Json).version
$name = "DS2ModLoader-$version"
$stage = Join-Path $root "dist\$name"
$zip = Join-Path $root "dist\$name.zip"

Remove-Item $stage, $zip -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $stage | Out-Null
Copy-Item "target\release\dsmod-launcher.exe" (Join-Path $stage "DS2 Mod Loader.exe")
Copy-Item "LICENSE" (Join-Path $stage "LICENSE.txt")
Copy-Item "scripts\README.txt" (Join-Path $stage "README.txt")

Compress-Archive -Path "$stage\*" -DestinationPath $zip
Remove-Item $stage -Recurse -Force
Write-Host "Created $zip"
