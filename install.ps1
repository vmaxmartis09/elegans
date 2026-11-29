# ==============================================================================
# ELEGANS: 6-AGENT MASTER FRONTEND SWARM INSTALLER (WINDOWS POWERSHELL)
# 100% Rust Engine · Zero Python · Universal Agent Harness Compatibility
# ==============================================================================

param (
    [string]$TargetDir = "."
)

$ErrorActionPreference = 'Stop'
$TargetDir = (Resolve-Path -LiteralPath $TargetDir).Path
Write-Host "✨ Đang cài đặt Elegans vào: $TargetDir" -ForegroundColor Cyan

# 1. Tạo cây thư mục chuẩn
$dirs = @(
    "$TargetDir\ai\bin",
    "$TargetDir\ai\skills",
    "$TargetDir\.claude\agents",
    "$TargetDir\.claude\skills",
    "$TargetDir\.agents\plugins\fe-master-team\agents",
    "$TargetDir\.opencode",
    "$TargetDir\.antigravity-plugin",
    "$TargetDir\rules"
)
foreach ($d in $dirs) {
    if (-not (Test-Path $d)) {
        New-Item -ItemType Directory -Path $d -Force | Out-Null
    }
}

# 2. Cài đặt binary fe-core.exe
$ScriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
if (Test-Path "$ScriptDir\ai\bin\fe-core.exe") {
    Copy-Item "$ScriptDir\ai\bin\fe-core.exe" "$TargetDir\ai\bin\fe-core.exe" -Force
} elseif (Get-Command cargo -ErrorAction SilentlyContinue) {
    Write-Host "🦀 Đang biên dịch fe-core bằng Cargo trên Windows..." -ForegroundColor Yellow
    Push-Location -LiteralPath $ScriptDir
    try {
        cargo build --release --locked
        if ($LASTEXITCODE -ne 0) { throw "Cargo build failed ($LASTEXITCODE)" }
        Copy-Item -LiteralPath "target\release\fe-core.exe" -Destination "$TargetDir\ai\bin\fe-core.exe" -Force
    } finally {
        Pop-Location
    }
} else { throw "Install Rust and Cargo to build fe-core from this checkout." }

# 3. Sao chép Agents & Skills
if (Test-Path "$ScriptDir\agents") {
    New-Item -ItemType Directory -Path "$TargetDir\.agents\agents" -Force | Out-Null
    Copy-Item "$ScriptDir\agents\*.md" "$TargetDir\.agents\agents\" -Force
    Copy-Item "$ScriptDir\agents\*.md" "$TargetDir\.claude\agents\" -Force
    Copy-Item "$ScriptDir\agents\*.md" "$TargetDir\.agents\plugins\fe-master-team\agents\" -Force
}

if (Test-Path "$ScriptDir\skills") {
    Copy-Item -Recurse "$ScriptDir\skills\*" "$TargetDir\ai\skills\" -Force
    Copy-Item -Recurse "$ScriptDir\skills\*" "$TargetDir\.claude\skills\" -Force
}

# 4. Sao chép Templates & Hooks
if (Test-Path "$ScriptDir\templates") {
    Copy-Item "$ScriptDir\templates\.claude\settings.json" "$TargetDir\.claude\settings.json" -Force
    Copy-Item "$ScriptDir\templates\.agents\hooks.json" "$TargetDir\.agents\hooks.json" -Force
    Copy-Item "$ScriptDir\templates\.opencode\opencode.json" "$TargetDir\opencode.json" -Force
    Copy-Item "$ScriptDir\templates\.cursorrules" "$TargetDir\.cursorrules" -Force
    Copy-Item "$ScriptDir\templates\.cursorrules" "$TargetDir\.windsurfrules" -Force
    Copy-Item "$ScriptDir\templates\AGENTS.md" "$TargetDir\AGENTS.md" -Force
    if (Test-Path "$ScriptDir\templates\.antigravity-plugin") {
        Copy-Item -Recurse "$ScriptDir\templates\.antigravity-plugin\*" "$TargetDir\.antigravity-plugin\" -Force
    }
    if (Test-Path "$ScriptDir\templates\rules") {
        Copy-Item -Recurse "$ScriptDir\templates\rules\*" "$TargetDir\rules\" -Force
    }
}

# 5. Đồng bộ
if (Test-Path "$TargetDir\ai\bin\fe-core.exe") {
    Push-Location $TargetDir
    & ".\ai\bin\fe-core.exe" sync --check | Out-Null
    if ($LASTEXITCODE -ne 0) { throw 'Elegans sync verification failed' }
    Pop-Location
}

Write-Host ""
Write-Host "==========================================================================" -ForegroundColor Green
Write-Host "🎉 CHÚC MỪNG NGÀI VMAX! HỆ THỐNG ELEGANS ĐÃ ĐƯỢC CÀI ĐẶT THÀNH CÔNG!" -ForegroundColor Green
Write-Host "==========================================================================" -ForegroundColor Green
Write-Host "🏷️  6 Subagents sẵn sàng trên Windows & Mac" -ForegroundColor Cyan
Write-Host "🌐 Trình duyệt Ego Lite: Tự động phát hiện qua %LOCALAPPDATA%\ego" -ForegroundColor Cyan
Write-Host "🤖 Tương thích 100%: Claude Code · Antigravity · OpenCode · Codex · Cursor" -ForegroundColor Cyan
Write-Host "⚡ Lõi Rust fe-core: Sẵn sàng tại .\ai\bin\fe-core.exe" -ForegroundColor Cyan
Write-Host "==========================================================================" -ForegroundColor Green
