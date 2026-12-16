# GitHub Windows runners provide vcpkg on PATH. The Rust vcpkg crate
# also needs the installation root in the environment of later steps.
$ErrorActionPreference = 'Stop'
$vcpkg = (Get-Command vcpkg.exe -CommandType Application).Source
$root = Split-Path -Parent $vcpkg
$triplet = 'x64-windows-static-md'
& $vcpkg install "openssl:$triplet"
if ($LASTEXITCODE -ne 0) { throw "OpenSSL installation failed ($LASTEXITCODE)" }
$header = Join-Path $root "installed\$triplet\include\openssl\ssl.h"
if (-not (Test-Path -LiteralPath $header)) { throw "OpenSSL header missing at $header" }
"VCPKG_ROOT=$root" >> $env:GITHUB_ENV
"VCPKGRS_TRIPLET=$triplet" >> $env:GITHUB_ENV
