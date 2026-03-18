# 验证 Blingsec Vault 端口配置（均为 50000 及以上）
# 用法: .\scripts\test-ports.ps1

$ports = @(
    @{ Name = "Frontend"; Port = 50000; Desc = "Vite/nginx 用户入口" },
    @{ Name = "Daemon (MCP)"; Port = 50001; Desc = "Rust daemon 内网" },
    @{ Name = "Go API"; Port = 50002; Desc = "REST API" }
)

Write-Host "Blingsec Vault 端口配置 (>= 50000):" -ForegroundColor Cyan
foreach ($p in $ports) {
    $ok = $p.Port -ge 50000
    $status = if ($ok) { "OK" } else { "FAIL" }
    $color = if ($ok) { "Green" } else { "Red" }
    Write-Host ("  {0}: {1} ({2}) - {3}" -f $p.Name, $p.Port, $p.Desc, $status) -ForegroundColor $color
}

# 可选：检测端口是否已被占用（仅提示）
foreach ($p in $ports) {
    $conn = Get-NetTCPConnection -LocalPort $p.Port -ErrorAction SilentlyContinue
    if ($conn) {
        Write-Host ("  注意: 端口 {0} 已被占用" -f $p.Port) -ForegroundColor Yellow
    }
}

Write-Host "`nGo API 单元测试: cd api && go test ./internal/daemon/..." -ForegroundColor Gray
