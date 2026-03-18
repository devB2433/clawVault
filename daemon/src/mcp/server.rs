//! MCP 服务器

use axum::{routing::{any, get, post}, Router};
use std::net::SocketAddr;
use std::sync::Arc;

use crate::AppState;

pub async fn start_server(addr: SocketAddr, state: Arc<AppState>) {
    let app = Router::new()
        .route("/mcp", post(crate::mcp::handler::handle_mcp))
        .route("/health", get(crate::mcp::handler::handle_health))
        .route("/proxy", any(crate::proxy::handle_proxy))
        .route("/proxy/*path", any(crate::proxy::handle_proxy_path))
        .with_state(state);

    let listener = tokio::net::TcpListener::bind(addr).await.unwrap();
    axum::serve(listener, app).await.unwrap();
}
