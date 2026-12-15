# Reml Windows bootstrap environment checker
#
# このスクリプトは Phase 2-3 で必要となる Windows 向け開発環境の依存関係を確認します。
# 仕様および計画書の参照:
#   - docs/plans/bootstrap-roadmap/2-3-ffi-contract-extension.md
#   - docs/plans/bootstrap-roadmap/2-6-windows-support.md
#
# 使い方:
#   pwsh.exe -NoLogo -File dev/toolchains/check-windows-bootstrap-env.ps1
#   pwsh.exe -NoLogo -File dev/toolchains/check-windows-bootstrap-env.ps1 -OutputJson reports/windows-env-check.json
#
# 出力:
#   - 標準出力に依存関係の有無とバージョンを一覧表示します。
#   - -OutputJson を指定すると、同じ内容を JSON で保存します。

[CmdletBinding()]
param(
    [string]$OutputJson = "",
    [switch]$FailOnMissing
)

Set-StrictMode -Version Latest

$setupScript = Join-Path $PSScriptRoot 'setup-windows-toolchain.ps1'
if (Test-Path -LiteralPath $setupScript) {
    . $setupScript -NoCheck -Quiet | Out-Null
} else {
    Write-Warning "setup-windows-toolchain.ps1 が見つからないため、PATH と MSVC の自動初期化をスキップします。"
}

function Invoke-VersionCommand {
    param(
        [scriptblock]$Command
    )

    try {
        $output = & $Command
        if ($LASTEXITCODE -ne 0) {
            return ""
        }
        if ($null -eq $output) {
            return ""
        }
        return ($output | Out-String).Trim()
    } catch {
        return ""
    }
}

$pcre2Prefix = if ($env:VCPKG_ROOT) {
    Join-Path $env:VCPKG_ROOT 'installed\x64-windows'
} else {
    '__missing_vcpkg_root__'
}

$checks = @(
    @{
        Name = "Rust/Cargo (MSVC)"
        Commands = @("rustc", "cargo", "rustup")
        Category = "core"
        Required = $true
        MinimumVersion = "stable"
        VersionCommand = { rustc -Vv }
    },
    @{
        Name = "Git"
        Commands = @("git")
        Category = "core"
        Required = $true
        MinimumVersion = "2.40"
        VersionCommand = { git --version }
    },
    @{
        Name = "Python"
        Commands = @("python")
        Category = "core"
        Required = $false
        MinimumVersion = "3.10"
        VersionCommand = { python --version }
    },
    @{
        Name = "Pip"
        Commands = @("pip")
        Category = "core"
        Required = $false
        MinimumVersion = "23.0"
        VersionCommand = { pip --version }
    },
    @{
        Name = "Bash (MSYS2/Git)"
        Commands = @("bash")
        Category = "core"
        Required = $false
        MinimumVersion = "4.0"
        VersionCommand = { bash --version | Select-Object -First 1 }
    },
    @{
        Name = "LLVM 19 full toolchain"
        Commands = @("clang", "clang-cl", "llc", "opt", "llvm-config", "llvm-ar", "llvm-lib", "llvm-nm")
        Category = "llvm"
        Required = $true
        MinimumVersion = "19.1"
        VersionCommand = { llvm-config --version }
    },
    @{
        Name = "MSVC toolchain (cl/link/lib)"
        Commands = @("cl", "link", "lib")
        Category = "msvc"
        Required = $true
        MinimumVersion = "19.38"
        VersionCommand = { cl }
    },
    @{
        Name = "CMake"
        Commands = @("cmake")
        Category = "build"
        Required = $true
        MinimumVersion = "3.27"
        VersionCommand = { cmake --version | Select-Object -First 1 }
    },
    @{
        Name = "Ninja"
        Commands = @("ninja")
        Category = "build"
        Required = $true
        MinimumVersion = "1.11"
        VersionCommand = { ninja --version }
    },
    @{
        Name = "vcpkg"
        Commands = @("vcpkg")
        Category = "build"
        Required = $true
        MinimumVersion = "2025"
        VersionCommand = { vcpkg version | Select-Object -First 1 }
    },
    @{
        Name = "PCRE2 x64-windows"
        Commands = @()
        Paths = @(
            (Join-Path $pcre2Prefix 'include\pcre2.h'),
            (Join-Path $pcre2Prefix 'lib\pcre2-8.lib'),
            (Join-Path $pcre2Prefix 'bin\pcre2-8.dll')
        )
        Category = "build"
        Required = $true
        MinimumVersion = "8-bit ABI"
        VersionCommand = { vcpkg list pcre2:x64-windows }
    },
    @{
        Name = "jq"
        Commands = @("jq")
        Category = "tools"
        Required = $false
        MinimumVersion = "1.6"
        VersionCommand = { jq --version }
    },
    @{
        Name = "7zip (7z)"
        Commands = @("7z")
        Category = "tools"
        Required = $false
        MinimumVersion = "22.0"
        VersionCommand = { 7z i | Where-Object { $_ -and $_.Trim() } | Select-Object -First 1 }
    }
)

$results = foreach ($check in $checks) {
    $commands = @()
    $locations = @()
    $present = $true

    foreach ($cmd in $check.Commands) {
        $cmdInfo = $null
        try {
            $cmdInfo = Get-Command $cmd -ErrorAction Stop
        } catch {
            $present = $false
        }

        if ($null -ne $cmdInfo) {
            $commands += $cmd
            $locations += $cmdInfo.Source
        } else {
            $commands += "$cmd (missing)"
        }
    }

    if ($check.ContainsKey("Paths")) {
        foreach ($requiredPath in $check.Paths) {
            if (Test-Path -LiteralPath $requiredPath -PathType Leaf) {
                $locations += $requiredPath
            } else {
                $present = $false
                $commands += "$requiredPath (missing)"
            }
        }
    }

    $version = ""
    if ($present -and $check.ContainsKey("VersionCommand") -and $null -ne $check.VersionCommand) {
        $version = Invoke-VersionCommand -Command $check.VersionCommand
    }
    if ($check.Name -eq "LLVM 19 full toolchain" -and $version -notmatch '^19\.(1|[2-9]|[1-9][0-9])') {
        $present = $false
    }
    if ($check.Name -eq "Rust/Cargo (MSVC)" -and $version -notmatch 'host: x86_64-pc-windows-msvc') {
        $present = $false
    }

    [PSCustomObject]@{
        Name = $check.Name
        Present = $present
        Commands = ($commands -join ", ")
        Locations = if ($locations.Count -gt 0) { $locations -join "; " } else { "" }
        MinimumVersion = $check.MinimumVersion
        DetectedVersion = $version
        Required = $check.Required
        Category = $check.Category
    }
}

$results | Sort-Object -Property @{Expression = "Required"; Descending = $true}, @{Expression = "Category"; Descending = $false}, @{Expression = "Name"; Descending = $false} | Format-Table -AutoSize

if ($OutputJson -and $OutputJson.Trim().Length -gt 0) {
    $jsonPath = Resolve-Path -Path $OutputJson -ErrorAction SilentlyContinue
    if (-not $jsonPath) {
        $jsonPath = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($OutputJson)
    } else {
        $jsonPath = $jsonPath.ProviderPath
    }

    $results | ConvertTo-Json -Depth 3 | Out-File -FilePath $jsonPath -Encoding utf8
    Write-Host ("JSON report written to {0}" -f $jsonPath)
}

if ($FailOnMissing -and ($results | Where-Object { $_.Required -and -not $_.Present })) {
    throw "Windows compiler prerequisites are incomplete. See the table above."
}
