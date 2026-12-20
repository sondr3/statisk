use std::{
    net::{Ipv4Addr, SocketAddr},
    path::Path,
};

use anyhow::{Context, Result};
use axum::{
    Router,
    extract::{
        ConnectInfo, State, WebSocketUpgrade,
        ws::{Message, WebSocket},
    },
    response::IntoResponse,
    routing::get,
};
use serde_json::json;
use tokio::{net::TcpListener, sync::watch::Sender};
use tower_http::{
    services::{ServeDir, ServeFile},
    trace::TraceLayer,
};

use crate::events::Status;

pub async fn bind(port: u16) -> Result<TcpListener> {
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    TcpListener::bind(addr)
        .await
        .with_context(|| format!("could not listen on {addr}"))
}

pub async fn serve(
    listener: TcpListener,
    root: &Path,
    tx: Sender<Status>,
    precompressed: bool,
) -> Result<()> {
    axum::serve(
        listener,
        router(root, tx, precompressed).into_make_service_with_connect_info::<SocketAddr>(),
    )
    .await
    .context("Failed to start server")
}

fn router(root: &Path, tx: Sender<Status>, precompressed: bool) -> Router {
    let mut files = ServeDir::new(root).append_index_html_on_directories(true);
    if precompressed {
        files = files
            .precompressed_br()
            .precompressed_zstd()
            .precompressed_gzip();
    }

    Router::new()
        .fallback_service(files.not_found_service(ServeFile::new(root.join("404.html"))))
        .route("/_ws", get(ws_handler))
        .layer(TraceLayer::new_for_http())
        .with_state(tx)
}

async fn ws_handler(
    ws: WebSocketUpgrade,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    State(tx): State<Sender<Status>>,
) -> impl IntoResponse {
    ws.on_upgrade(move |socket| handle_socket(socket, tx, addr))
}

fn message(status: &Status) -> Message {
    let message = match &status.error {
        Some(error) => json!({ "type": "error", "message": error }),
        None => json!({ "type": "reload" }),
    };
    Message::Text(message.to_string().into())
}

async fn handle_socket(mut socket: WebSocket, tx: Sender<Status>, addr: SocketAddr) {
    tracing::debug!("{addr} connected");
    let mut rx = tx.subscribe();

    let current = rx.borrow_and_update().clone();
    if current.error.is_some() && socket.send(message(&current)).await.is_err() {
        return;
    }

    while rx.changed().await.is_ok() {
        let status = rx.borrow_and_update().clone();
        if socket.send(message(&status)).await.is_err() {
            break;
        }
    }
}
