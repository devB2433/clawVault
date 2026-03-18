#!/usr/bin/env bash
# 服务端模式启动脚本（Docker Compose）
# 部署到 Linux 服务器使用
set -e

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJECT_ROOT="$(dirname "$SCRIPT_DIR")"
COMPOSE_FILE="$PROJECT_ROOT/docker/docker-compose.yml"

# 检查 .env 文件，提示设置 JWT_SECRET
ENV_FILE="$PROJECT_ROOT/docker/.env"
if [ ! -f "$ENV_FILE" ]; then
    echo "==> Creating docker/.env with a random JWT_SECRET..."
    JWT_SECRET=$(openssl rand -hex 32 2>/dev/null || head -c 32 /dev/urandom | base64 | tr -d '=+/' | head -c 64)
    echo "JWT_SECRET=$JWT_SECRET" > "$ENV_FILE"
    echo "    JWT_SECRET written to docker/.env (keep this file secret!)"
fi

echo "==> Starting Blingsec Vault in SERVER mode..."
docker compose -f "$COMPOSE_FILE" --env-file "$ENV_FILE" up -d --build

echo ""
echo "==> Blingsec Vault SERVER mode running:"
echo "    Frontend: http://localhost:50000"
echo "    (API and daemon are internal, accessed via nginx reverse proxy)"
echo ""
echo "To view logs:  docker compose -f docker/docker-compose.yml logs -f"
echo "To stop:       docker compose -f docker/docker-compose.yml down"
