# Stage the Windows compiler next to all DLLs and run a checkout-independent smoke test.

[CmdletBinding()]
param(
    [ValidateSet('debug', 'release')]
    [string]$Profile = 'debug',
    [string]$OutputDirectory = '',
    [switch]$SkipSmoke
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$repositoryRoot = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).ProviderPath
. (Join-Path $PSScriptRoot 'setup-windows-toolchain.ps1') -NoCheck -Quiet

if ([string]::IsNullOrWhiteSpace($OutputDirectory)) {
    $OutputDirectory = Join-Path $repositoryRoot "artifacts\windows-x64-$Profile"
}
$stage = [System.IO.Path]::GetFullPath($OutputDirectory)

$executionTarget = Get-RemlCargoOutput $repositoryRoot 'tools\reml' $Profile
$runtimeTarget = Get-RemlCargoOutput $repositoryRoot 'runtime' $Profile
$frontendTarget = Get-RemlCargoOutput $repositoryRoot 'compiler\frontend' $Profile
$backendTarget = Get-RemlCargoOutput $repositoryRoot 'compiler\backend\llvm' $Profile
$files = @{
    (Join-Path $executionTarget 'reml.exe') = 'reml.exe'
    (Join-Path $executionTarget 'reml_orc_executor.exe') = 'reml_orc_executor.exe'
    (Join-Path $executionTarget 'reml_mir_dap.exe') = 'reml_mir_dap.exe'
    (Join-Path $frontendTarget 'reml_frontend.exe') = 'reml_frontend.exe'
    (Join-Path $backendTarget 'reml_backend.exe') = 'reml_backend.exe'
    (Join-Path $runtimeTarget 'reml_runtime.dll') = 'reml_runtime.dll'
    (Join-Path $runtimeTarget 'reml_runtime.dll.lib') = 'reml_runtime.dll.lib'
    (Join-Path $runtimeTarget 'reml_runtime.lib') = 'reml_runtime_rust.lib'
    (Join-Path $repositoryRoot 'runtime\native\build\reml_runtime.lib') = 'reml_runtime_native.lib'
    (Join-Path $env:VCPKG_ROOT 'installed\x64-windows\bin\pcre2-8.dll') = 'pcre2-8.dll'
    (Join-Path $env:VCPKG_ROOT 'installed\x64-windows\lib\pcre2-8.lib') = 'pcre2-8.lib'
    (Join-Path $env:VCPKG_ROOT 'installed\x64-windows\share\pcre2\copyright') = 'licenses\pcre2.txt'
    (Join-Path $repositoryRoot 'compiler\frontend\tests\cli_examples\add.reml') = 'examples\add.reml'
    (Join-Path $PSScriptRoot 'windows-package-README.md') = 'README.md'
}
foreach ($name in Get-Content -LiteralPath (Join-Path $repositoryRoot 'dev\release\licenses.txt')) {
    $files[(Join-Path $repositoryRoot $name)] = Join-Path 'licenses' $name
}
foreach ($source in $files.Keys) {
    if (-not (Test-Path -LiteralPath $source -PathType Leaf)) {
        throw "Required package artifact is missing: $source"
    }
}

if (Test-Path -LiteralPath $stage) {
    Remove-Item -LiteralPath $stage -Recurse -Force
}
New-Item -ItemType Directory -Path $stage | Out-Null
New-Item -ItemType Directory -Path (Join-Path $stage 'examples') | Out-Null
New-Item -ItemType Directory -Path (Join-Path $stage 'licenses') | Out-Null
foreach ($source in $files.Keys) {
    $destination = Join-Path $stage $files[$source]
    Copy-Item -LiteralPath $source -Destination $destination
    if ($files[$source].StartsWith('licenses\') -and
        (Get-FileHash -LiteralPath $source).Hash -ne (Get-FileHash -LiteralPath $destination).Hash) {
        throw "配布物の表示が原本と一致しません。 $destination"
    }
}

if (-not $SkipSmoke) {
    $previousPaths = @{}
    Push-Location $stage
    try {
        foreach ($key in 'REML_FRONTEND', 'REML_BACKEND', 'REML_RUNTIME_PATH', 'REML_RUST_RUNTIME_PATH') {
            $previousPaths[$key] = [Environment]::GetEnvironmentVariable($key)
            [Environment]::SetEnvironmentVariable($key, $null)
        }
        & (Join-Path $stage 'reml_mir_dap.exe') --help
        if ($LASTEXITCODE -ne 0) {
            throw "配布した MIR デバッガが起動できません。終了値 $LASTEXITCODE"
        }
        & (Join-Path $stage 'reml.exe') run --engine mir (Join-Path $stage 'examples\add.reml')
        if ($LASTEXITCODE -ne 0) {
            throw "Packaged MIR smoke failed with exit code $LASTEXITCODE"
        }
        & (Join-Path $stage 'reml.exe') run --engine llvm_jit --jit-driver orc --jit-isolation executor --capability jit (Join-Path $stage 'examples\add.reml')
        if ($LASTEXITCODE -ne 0) {
            throw "Packaged ORC smoke failed with exit code $LASTEXITCODE"
        }
    } finally {
        foreach ($key in $previousPaths.Keys) {
            [Environment]::SetEnvironmentVariable($key, $previousPaths[$key])
        }
        Pop-Location
    }
}

Write-Host "Windows compiler package staged at $stage" -ForegroundColor Green
