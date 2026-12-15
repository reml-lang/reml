# Reml Windows toolchain setup helper
#
# このスクリプトはローカル開発環境および CI で共通利用できるよう、
# PowerShell プロファイルの PATH 初期化と MSVC ツールチェーンの有効化処理を再現します。
# 既定では check-windows-bootstrap-env.ps1 を連続実行し、診断結果を出力します。
#
# 使い方（環境のみ設定）:
#   .\dev\toolchains\setup-windows-toolchain.ps1 -NoCheck
#   . .\dev\toolchains\setup-windows-toolchain.ps1 -NoCheck   # 現在のセッションに適用
#
# 使い方（環境設定 + 診断 JSON 出力）:
#   pwsh -NoLogo -File dev/toolchains/setup-windows-toolchain.ps1 -CheckOutputJson reports/windows-env-check.json
#

[CmdletBinding()]
param(
    [switch]$NoCheck,
    [string]$CheckOutputJson = "",
    [switch]$SkipMsvc,
    [switch]$Quiet
)

Set-StrictMode -Version Latest

function Get-RemlCargoOutput {
    param([string]$Repository, [string]$Crate, [string]$Configuration)
    $target = if ($env:CARGO_TARGET_DIR) {
        [IO.Path]::GetFullPath($env:CARGO_TARGET_DIR, $Repository)
    } else {
        Join-Path $Repository "$Crate\target"
    }
    Join-Path $target $Configuration
}

function Add-RemlPathFront {
    param([string]$PathEntry)

    if ([string]::IsNullOrWhiteSpace($PathEntry)) {
        return
    }

    $expanded = [System.Environment]::ExpandEnvironmentVariables($PathEntry.Trim())
    $normalized = $expanded.TrimEnd('\')

    if (-not (Test-Path -LiteralPath $normalized -PathType Container)) {
        return
    }

    $segments = @()
    if ($env:PATH) {
        $segments = $env:PATH -split ';'
    }

    $filtered = $segments | Where-Object { $_.TrimEnd('\') -and ($_.TrimEnd('\') -ine $normalized) }
    $env:PATH = [string]::Join(';', @($normalized) + $filtered)
}

function Initialize-RemlPreferredPaths {
    $preferredPaths = @(
        "$env:USERPROFILE\.cargo\bin",
        "$env:LOCALAPPDATA\opam\reml-521\bin",
        "$env:LOCALAPPDATA\Microsoft\WinGet\Links",
        'C:\Program Files\Git\cmd',
        'C:\Program Files\Git\bin',
        'C:\msys64\mingw64\bin',
        'C:\Program Files\7-Zip',
        'C:\Program Files\LLVM\bin',
        'C:\llvm\LLVM-19.1.1-Windows-X64\bin',
        'C:\Program Files\CMake\bin',
        'C:\Program Files\Microsoft Visual Studio\2022\Community\Common7\IDE\CommonExtensions\Microsoft\CMake\Ninja',
        'C:\Program Files\Microsoft Visual Studio\2022\BuildTools\Common7\IDE\CommonExtensions\Microsoft\CMake\Ninja',
        "$env:USERPROFILE\vcpkg"
    )

    $archiveRoot = 'C:\llvm'
    if (Test-Path -LiteralPath $archiveRoot -PathType Container) {
        $preferredPaths += Get-ChildItem -LiteralPath $archiveRoot -Directory -ErrorAction SilentlyContinue |
            Where-Object { $_.Name -like 'clang+llvm-19.*-x86_64-pc-windows-msvc' } |
            Sort-Object -Property Name |
            ForEach-Object { Join-Path $_.FullName 'bin' }
    }

    foreach ($path in $preferredPaths) {
        Add-RemlPathFront -PathEntry $path
    }

    $llvmConfig = if ($env:LLVM_CONFIG) {
        Get-Command $env:LLVM_CONFIG -ErrorAction SilentlyContinue
    }
    if (-not $llvmConfig) {
        $llvmConfig = Get-Command llvm-config -ErrorAction SilentlyContinue
    }
    if ($llvmConfig) {
        $llvmBin = Split-Path -Parent $llvmConfig.Source
        Add-RemlPathFront -PathEntry $llvmBin
        $env:LLVM_CONFIG = $llvmConfig.Source
        $env:CXX = Join-Path $llvmBin 'clang-cl.exe'
        $env:LLVM_AR = Join-Path $llvmBin 'llvm-ar.exe'
        $env:LLVM_LIB = Join-Path $llvmBin 'llvm-lib.exe'
        $env:LLVM_NM = Join-Path $llvmBin 'llvm-nm.exe'
    }

    if (-not $env:VCPKG_ROOT) {
        $vcpkg = Get-Command vcpkg -ErrorAction SilentlyContinue
        if ($vcpkg) {
            $env:VCPKG_ROOT = Split-Path -Parent $vcpkg.Source
        } elseif (Test-Path -LiteralPath "$env:USERPROFILE\vcpkg") {
            $env:VCPKG_ROOT = "$env:USERPROFILE\vcpkg"
        }
    }
    if ($env:VCPKG_ROOT) {
        Add-RemlPathFront -PathEntry $env:VCPKG_ROOT
        $pcre2Prefix = Join-Path $env:VCPKG_ROOT 'installed\x64-windows'
        if (Test-Path -LiteralPath $pcre2Prefix -PathType Container) {
            $env:PCRE2_PREFIX = $pcre2Prefix
            $env:CMAKE_PREFIX_PATH = $pcre2Prefix
            Add-RemlPathFront -PathEntry (Join-Path $pcre2Prefix 'bin')
        }
    }
}

function Invoke-RemlMsvcEnvironment {
    param([switch]$Quiet)

    $remlMsvc = Get-Command -Name reml-msvc-env -ErrorAction SilentlyContinue
    if ($remlMsvc) {
        & reml-msvc-env | Out-Null
        if (-not $Quiet) {
            Write-Host "MSVC 環境を reml-msvc-env でアクティベートしました。" -ForegroundColor Green
        }
        return $true
    }

    $vcvarsCandidates = @(
        'C:\Program Files\Microsoft Visual Studio\2022\Community\VC\Auxiliary\Build\vcvars64.bat',
        'C:\Program Files\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat',
        'C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat'
    )
    $vswhere = Join-Path "${env:ProgramFiles(x86)}" 'Microsoft Visual Studio\Installer\vswhere.exe'
    if (Test-Path -LiteralPath $vswhere -PathType Leaf) {
        $installation = & $vswhere -latest -products '*' -version '[17.0,18.0)' `
            -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
        if ($installation) {
            $vcvarsCandidates = @(Join-Path $installation 'VC\Auxiliary\Build\vcvars64.bat') + $vcvarsCandidates
        }
    }

    foreach ($vcvars in $vcvarsCandidates) {
        if (-not (Test-Path -LiteralPath $vcvars)) {
            continue
        }

        try {
            $vcvarsCommand = 'call "' + $vcvars + '" >nul && set'
            $vcvarsOutput = & cmd.exe /d /s /c $vcvarsCommand
        } catch {
            continue
        }

        if (-not $vcvarsOutput) {
            continue
        }

        $seenMsvcVariables = @{}
        foreach ($line in (($vcvarsOutput | Out-String) -split "`r?`n")) {
            if ($line -match '^([^=]+)=(.*)$') {
                $name = $matches[1]
                $value = $matches[2]
                if (($name -in @('PATH', 'INCLUDE', 'LIB', 'LIBPATH', 'WindowsSDKVersion', 'VSINSTALLDIR', 'VCINSTALLDIR')) -and -not $seenMsvcVariables.ContainsKey($name)) {
                    [System.Environment]::SetEnvironmentVariable($name, $value, 'Process')
                    $seenMsvcVariables[$name] = $true
                }
            }
        }

        if (-not $Quiet) {
            Write-Host ("MSVC 環境を vcvars64.bat でアクティベートしました: {0}" -f (Split-Path -Path $vcvars -Parent)) -ForegroundColor Green
        }
        return $true
    }

    if (-not $Quiet) {
        Write-Warning "MSVC 環境を自動設定できませんでした。Visual Studio Build Tools のインストールと PATH を確認してください。"
    }
    return $false
}

function Invoke-RemlWindowsToolchainSetup {
    param(
        [switch]$SkipMsvc,
        [switch]$Quiet
    )

    Initialize-RemlPreferredPaths
    if (-not $SkipMsvc) {
        Invoke-RemlMsvcEnvironment -Quiet:$Quiet | Out-Null
    }
    Initialize-RemlPreferredPaths
}

Invoke-RemlWindowsToolchainSetup -SkipMsvc:$SkipMsvc -Quiet:$Quiet

if (-not $NoCheck) {
    $checkScript = Join-Path $PSScriptRoot 'check-windows-bootstrap-env.ps1'
    if (-not (Test-Path -LiteralPath $checkScript)) {
        throw "check-windows-bootstrap-env.ps1 が見つかりません。($checkScript)"
    }

    $checkArgs = @{}
    if (-not [string]::IsNullOrWhiteSpace($CheckOutputJson)) {
        $checkArgs['OutputJson'] = $CheckOutputJson
    }

    if ($checkArgs.Count -gt 0) {
        & $checkScript @checkArgs
    } else {
        & $checkScript
    }
}
