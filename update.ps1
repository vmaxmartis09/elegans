# ==============================================================================
# ELEGANS UPDATE SCRIPT (WINDOWS POWERSHELL)
# ==============================================================================
param (
    [string]$TargetDir = "."
)
$TmpDir = Join-Path ([System.IO.Path]::GetTempPath()) ("elegans-upd-" + [System.Guid]::NewGuid().ToString("N"))
Write-Host "🔄 Đang cập nhật Elegans tại thư mục: $TargetDir..." -ForegroundColor Cyan
try {
    git clone --depth=1 https://github.com/vmaxmartis09/elegans.git $TmpDir
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    & (Join-Path $TmpDir "install.ps1") -TargetDir $TargetDir
} finally {
    if (Test-Path $TmpDir) {
        Remove-Item -Recurse -Force $TmpDir
    }
}
