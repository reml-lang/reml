# Build and test the Reml compiler with the supported Windows/MSVC toolchain.

[CmdletBinding()]
param(
    [ValidateSet('Debug', 'Release')]
    [string]$Configuration = 'Debug',
    [switch]$SkipTests,
    [switch]$SkipOrc
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

if (-not $IsWindows) {
    throw 'build-windows-compiler.ps1 must be run on Windows.'
}

$repositoryRoot = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).ProviderPath
. (Join-Path $PSScriptRoot 'setup-windows-toolchain.ps1') -NoCheck -Quiet
& (Join-Path $PSScriptRoot 'check-windows-bootstrap-env.ps1') -FailOnMissing

function Invoke-Checked {
    param(
        [Parameter(Mandatory)] [string]$Program,
        [Parameter(Mandatory)] [string[]]$Arguments
    )
    Write-Host ("+ {0} {1}" -f $Program, ($Arguments -join ' ')) -ForegroundColor Cyan
    & $Program @Arguments
    if ($LASTEXITCODE -ne 0) {
        throw "Command failed with exit code ${LASTEXITCODE}: $Program"
    }
}

function Test-RemlOutput {
    param([string]$Reml, [string]$Source, [string]$Engine, [string[]]$EngineOptions = @())
    $output = Invoke-Checked $Reml (@('run', '--engine', $Engine) + $EngineOptions + @($Source))
    if (($output -join "`n") -cne 'reml-jit-stdout') {
        throw "$Engine の標準出力が期待値と一致しません。"
    }
    Write-Host "$Engine で標準出力を確認しました。"
}

$cargo = (Get-Command cargo -ErrorAction Stop).Source
$cmake = (Get-Command cmake -ErrorAction Stop).Source
$ninja = (Get-Command ninja -ErrorAction Stop).Source
$profile = if ($Configuration -eq 'Release') { 'release' } else { 'debug' }
$cargoProfile = if ($Configuration -eq 'Release') { @('--release') } else { @() }
$nativeSource = Join-Path $repositoryRoot 'runtime\native'
$nativeBuild = Join-Path $nativeSource 'build'
$runtimeTarget = Get-RemlCargoOutput $repositoryRoot 'runtime' $profile
$executionTarget = Get-RemlCargoOutput $repositoryRoot 'tools\reml' $profile
$frontendTarget = Get-RemlCargoOutput $repositoryRoot 'compiler\frontend' $profile
$backendTarget = Get-RemlCargoOutput $repositoryRoot 'compiler\backend\llvm' $profile
$previousPaths = @{}
foreach ($key in 'REML_FRONTEND', 'REML_BACKEND', 'REML_RUNTIME_PATH', 'REML_RUST_RUNTIME_PATH') {
    $previousPaths[$key] = [Environment]::GetEnvironmentVariable($key)
}

Push-Location $repositoryRoot
try {
    Invoke-Checked $cmake @(
        '-S', $nativeSource,
        '-B', $nativeBuild,
        '-G', 'Ninja',
        "-DCMAKE_C_COMPILER=$((Get-Command clang -ErrorAction Stop).Source)",
        "-DCMAKE_MAKE_PROGRAM=$ninja",
        "-DCMAKE_BUILD_TYPE=$Configuration",
        "-DCMAKE_PREFIX_PATH=$env:CMAKE_PREFIX_PATH",
        '-DBUILD_TESTING=OFF'
    )
    Invoke-Checked $cmake @('--build', $nativeBuild, '--config', $Configuration)

    Invoke-Checked $cargo (@('build', '--locked', '--manifest-path', 'runtime/Cargo.toml', '--lib') + $cargoProfile)
    Invoke-Checked $cargo (@('build', '--locked', '--manifest-path', 'compiler/frontend/Cargo.toml', '--bins') + $cargoProfile)
    Invoke-Checked $cargo (@('build', '--locked', '--manifest-path', 'compiler/backend/llvm/Cargo.toml', '--bin', 'reml_backend') + $cargoProfile)

    $env:REML_ORC_NATIVE_ARCHIVE = Join-Path $nativeBuild 'reml_runtime.lib'
    $env:REML_ORC_RUNTIME_DYNAMIC = Join-Path $runtimeTarget 'reml_runtime.dll'
    $executionBuild = @('build', '--locked', '--manifest-path', 'tools/reml/Cargo.toml', '--bins') + $cargoProfile
    if (-not $SkipOrc) {
        $executionBuild += @('--features', 'orc-jit')
    }
    Invoke-Checked $cargo $executionBuild

    $env:REML_FRONTEND = Join-Path $frontendTarget 'reml_frontend.exe'
    $env:REML_BACKEND = Join-Path $backendTarget 'reml_backend.exe'
    $env:REML_RUNTIME_PATH = Join-Path $nativeBuild 'reml_runtime.lib'
    $env:REML_RUST_RUNTIME_PATH = Join-Path $runtimeTarget 'reml_runtime.lib'
    $reml = Join-Path $executionTarget 'reml.exe'
    if (-not $SkipOrc) {
        # The isolated ORC executor loads these DLLs from its own directory.
        Copy-Item -LiteralPath $env:REML_ORC_RUNTIME_DYNAMIC -Destination $executionTarget -Force
        Copy-Item -LiteralPath (Join-Path $env:PCRE2_PREFIX 'bin\pcre2-8.dll') -Destination $executionTarget -Force
    }
    $sample = Join-Path $repositoryRoot 'tests\examples\execution\println_runtime.reml'
    Test-RemlOutput $reml $sample 'mir'
    Test-RemlOutput $reml $sample 'aot'
    if (-not $SkipOrc) {
        Test-RemlOutput $reml $sample 'llvm_jit' @(
            '--jit-driver', 'orc', '--jit-isolation', 'executor', '--capability', 'jit'
        )
    }

    if (-not $SkipTests) {
        $runtimeArchive = Join-Path $runtimeTarget 'reml_runtime.lib'
        Invoke-Checked $cmake @('-B', $nativeBuild, '-S', $nativeSource,
            '-DBUILD_TESTING=ON', "-DREML_RUNTIME_RUST_TEST_ARCHIVE=$runtimeArchive")
        Invoke-Checked $cmake @('--build', $nativeBuild, '--config', $Configuration)
        Invoke-Checked 'ctest' @('--test-dir', $nativeBuild, '-C', $Configuration, '--output-on-failure')

        foreach ($manifest in @(
            'compiler/syntax/Cargo.toml',
            'compiler/contracts/Cargo.toml',
            'runtime/hosts/adapter/Cargo.toml',
            'tools/bindgen/Cargo.toml',
            'compiler/interpreter/Cargo.toml',
            'compiler/backend/llvm/Cargo.toml',
            'runtime/Cargo.toml',
            'compiler/frontend/Cargo.toml',
            'compiler/execution/Cargo.toml',
            'tools/reml/Cargo.toml'
        )) {
            $testArguments = @('test', '--locked', '--manifest-path', $manifest, '--no-fail-fast') + $cargoProfile
            if ($manifest -eq 'runtime/Cargo.toml') {
                # Runtime integration tests mutate process-wide environment and
                # native global state; serialize them on Windows. rustdoc's
                # runtime doctest harness does not terminate on Windows yet,
                # while Unix CI continues to cover those documentation tests.
                $testArguments += @('--lib', '--bins', '--tests', '--', '--test-threads=1')
            } elseif ($manifest -eq 'compiler/frontend/Cargo.toml') {
                # The frontend has many integration-test binaries. Limiting
                # concurrent link steps avoids intermittent MSVC LNK1104 failures
                # while Windows SDK import libraries are opened concurrently.
                $testArguments += @('--jobs', '2')
            }
            Invoke-Checked $cargo $testArguments
        }
        if (-not $SkipOrc) {
            Invoke-Checked $cargo (@(
                'test', '--locked', '--manifest-path', 'compiler/execution/Cargo.toml',
                '--features', 'orc-jit', '--lib', 'engines::orc::tests'
            ) + $cargoProfile)
        }
    }

    if (-not $SkipTests) {
        # The feature-free execution test build may replace reml.exe. Restore
        # the requested user-facing binary set before the engine E2E lanes.
        Invoke-Checked $cargo $executionBuild
    }

} finally {
    foreach ($key in $previousPaths.Keys) {
        [Environment]::SetEnvironmentVariable($key, $previousPaths[$key])
    }
    Pop-Location
}

Write-Host "Reml Windows compiler build completed ($Configuration)." -ForegroundColor Green
