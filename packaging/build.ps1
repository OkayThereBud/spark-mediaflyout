# Makes every package, for Windows and Linux. Needs Rust and Docker Desktop.
#   pwsh packaging/build.ps1 [-Formats deb,rpm] [-Arches x86_64] [-Maintainer 'Name <address>'] [-Url https://...]
param([string[]]$Formats, [string[]]$Arches, [string]$Maintainer, [string]$Url)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
# "-Formats deb,rpm" arrives as one text when started from another shell.
$Formats = $Formats -split '[, ]+' | Where-Object { $_ }
$Arches = $Arches -split '[, ]+' | Where-Object { $_ }
function Invoke-Checked([string]$Program, [string[]]$Arguments) {
    & $Program @Arguments
    if ($LASTEXITCODE) { throw "$Program ended with $LASTEXITCODE" }
}
Push-Location $root
try {
    if (-not $Formats -or ($Formats | Where-Object { $_ -in 'setup', 'msi', 'zip' })) {
        # The C runtime goes into the program, so that nothing has to be installed first.
        $before = $env:CARGO_ENCODED_RUSTFLAGS
        # Nor should it name the folders of the computer it was built on.
        $cargo = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $HOME '.cargo' }
        $env:CARGO_ENCODED_RUSTFLAGS = @('-Ctarget-feature=+crt-static', "--remap-path-prefix=$cargo=cargo",
            "--remap-path-prefix=$root=.", '-Clink-arg=/PDBALTPATH:%_PDB%') -join [char]0x1f
        try { Invoke-Checked cargo @('build', '--release', '--locked', '--target', 'x86_64-pc-windows-msvc') }
        finally { $env:CARGO_ENCODED_RUSTFLAGS = $before }
        New-Item -ItemType Directory -Force dist/windows | Out-Null
        $target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { 'target' }
        Copy-Item "$target/x86_64-pc-windows-msvc/release/spark-mediaflyout.exe" dist/windows/
    }
    New-Item -ItemType Directory -Force dist | Out-Null
    Invoke-Checked docker @('build', '-t', 'spark-mediaflyout-packaging', '-f', 'packaging/Dockerfile', 'packaging')
    Invoke-Checked docker @('run', '--rm', '-v', "${root}:/src", '-v', 'spark-mediaflyout-cache:/cache',
        '-e', "FORMATS=$Formats", '-e', "ARCHES=$Arches", '-e', "MAINTAINER=$Maintainer", '-e', "URL=$Url",
        'spark-mediaflyout-packaging', 'bash', 'packaging/pack.sh')
}
finally { Pop-Location }
