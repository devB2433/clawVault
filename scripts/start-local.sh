#!/usr/bin/env bash
# 本地模式启动脚本（开发/单机）
# 直接运行三个进程，无需 Docker
set -e

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJECT_ROOT="$(dirname "$SCRIPT_DIR")"

echo "==> Starting Blingsec Vault in LOCAL mode..."

# 检查是否已编译
if [ ! -f "$PROJECT_ROOT/daemon/target/release/blingsec-daemon" ]; then
    echo "==> Building daemon..."
    (cd "$PROJECT_ROOT/daemon" && cargo build --release)
fi

if [ ! -f "$PROJECT_ROOT/api/blingsec-api" ]; then
    echo "==> Building API..."
    (cd "$PROJECT_ROOT/api" && go build -o blingsec-api ./cmd/api)
fi

# 启动 daemon（后台）
echo "==> Starting daemon on :50001..."
VAULT_MODE=local \
    "$PROJECT_ROOT/daemon/target/release/blingsec-daemon" \
    --bind 127.0.0.1 --port 50001 &
DAEMON_PID=$!

sleep 1

# 启动 API（后台）
echo "==> Starting API on :50002..."
VAULT_MODE=local \
DAEMON_URL=http://127.0.0.1:50001 \
    "$PROJECT_ROOT/api/blingsec-api" &
API_PID=$!

sleep 1

# 启动前端开发服务器
echo "==> Starting frontend dev server on :50000..."
(cd "$PROJECT_ROOT/frontend" && npm run dev) &
FRONTEND_PID=$!

echo ""
echo "==> Blingsec Vault LOCAL mode running:"
echo "    Frontend: http://127.0.0.1:50000"
echo "    API:      http://127.0.0.1:50002"
echo "    Daemon:   http://127.0.0.1:50001"
echo ""
echo "Press Ctrl+C to stop all services."

# 捕获 Ctrl+C，停止所有子进程
trap "echo '==> Stopping...'; kill $DAEMON_PID $API_PID $FRONTEND_PID 2>/dev/null; exit 0" INT TERM

wait
