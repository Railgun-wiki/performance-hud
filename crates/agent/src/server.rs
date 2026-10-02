use axum::{
    extract::{
        ws::{Message, WebSocket, WebSocketUpgrade},
        Path, State,
    },
    http::{header, StatusCode},
    response::{IntoResponse, Response},
    routing::get,
    Json, Router,
};
use hud_protocol::{ClientMessage, Sample, ServerMessage, VERSION};
use rust_embed::RustEmbed;
use std::time::Duration;
use tokio::sync::watch;

#[derive(RustEmbed)]
#[folder = "../../web/dist/"]
struct Assets;
#[derive(Clone)]
pub struct ServerState {
    pub token: String,
    pub session_id: String,
    pub sample_interval_ms: u32,
    pub samples: watch::Receiver<Option<Sample>>,
}
pub fn router(state: ServerState) -> Router {
    Router::new()
        .route("/healthz", get(health))
        .route("/ws", get(upgrade))
        .route("/", get(index))
        .route("/{*path}", get(asset))
        .with_state(state)
}
async fn health(State(state): State<ServerState>) -> Json<serde_json::Value> {
    Json(
        serde_json::json!({"status":"ok","version":VERSION,"session_id":state.session_id,"sample_interval_ms":state.sample_interval_ms}),
    )
}
async fn index() -> Response {
    static_asset("index.html")
}
async fn asset(Path(path): Path<String>) -> Response {
    static_asset(&path)
}
fn static_asset(path: &str) -> Response {
    match Assets::get(path) {
        Some(file) => (
            [
                (
                    header::CONTENT_TYPE,
                    mime_guess::from_path(path)
                        .first_or_octet_stream()
                        .to_string(),
                ),
                (header::CACHE_CONTROL, "no-cache".to_string()),
            ],
            file.data.into_owned(),
        )
            .into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}
async fn upgrade(State(state): State<ServerState>, ws: WebSocketUpgrade) -> impl IntoResponse {
    ws.max_message_size(8192)
        .max_frame_size(8192)
        .on_upgrade(move |socket| stream(socket, state))
}
async fn send(socket: &mut WebSocket, message: &ServerMessage) -> bool {
    let Ok(text) = serde_json::to_string(message) else {
        return false;
    };
    matches!(
        tokio::time::timeout(
            Duration::from_secs(2),
            socket.send(Message::Text(text.into()))
        )
        .await,
        Ok(Ok(()))
    )
}
async fn fail(socket: &mut WebSocket, code: &str, message: &str) {
    send(
        socket,
        &ServerMessage::Error {
            code: code.into(),
            message: message.into(),
        },
    )
    .await;
    let _ = tokio::time::timeout(Duration::from_secs(1), socket.send(Message::Close(None))).await;
}
async fn stream(mut socket: WebSocket, mut state: ServerState) {
    let first = tokio::time::timeout(Duration::from_secs(5), socket.recv()).await;
    let auth = match first {
        Ok(Some(Ok(Message::Text(text)))) => serde_json::from_str::<ClientMessage>(&text).ok(),
        _ => None,
    };
    let Some(ClientMessage::Authenticate { version, token }) = auth else {
        fail(&mut socket, "invalid_message", "Authentication required").await;
        return;
    };
    if version != VERSION {
        fail(
            &mut socket,
            "incompatible_version",
            "Unsupported protocol version",
        )
        .await;
        return;
    }
    if !crate::token::matches(&state.token, &token) {
        fail(&mut socket, "authentication_failed", "Invalid access token").await;
        return;
    }
    if !send(
        &mut socket,
        &ServerMessage::Welcome {
            version: VERSION,
            session_id: state.session_id,
            sample_interval_ms: state.sample_interval_ms,
        },
    )
    .await
    {
        return;
    }
    let first = state.samples.borrow_and_update().clone();
    if let Some(sample) = first {
        if !send(&mut socket, &ServerMessage::Sample { sample }).await {
            return;
        }
    }
    let mut heartbeat = tokio::time::interval(Duration::from_secs(15));
    heartbeat.tick().await;
    let mut awaiting_pong = false;
    loop {
        tokio::select! {
            changed=state.samples.changed() => {
                if changed.is_err() { break; }
                let latest=state.samples.borrow_and_update().clone();
                if let Some(sample)=latest { if !send(&mut socket,&ServerMessage::Sample{sample}).await { break; } }
            }
            incoming=socket.recv() => match incoming {
                Some(Ok(Message::Pong(_))) => awaiting_pong=false,
                Some(Ok(Message::Ping(bytes))) => { if !matches!(tokio::time::timeout(Duration::from_secs(2),socket.send(Message::Pong(bytes))).await,Ok(Ok(()))) { break; } },
                Some(Ok(Message::Close(_))) | None | Some(Err(_)) => break,
                _ => {},
            },
            _=heartbeat.tick() => {
                if awaiting_pong { break; }
                awaiting_pong=true;
                if !matches!(tokio::time::timeout(Duration::from_secs(2),socket.send(Message::Ping(Vec::new().into()))).await,Ok(Ok(()))) { break; }
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use futures_util::{SinkExt, StreamExt};
    use tokio_tungstenite::{connect_async, tungstenite::Message as ClientWs};
    async fn start() -> (
        String,
        watch::Sender<Option<Sample>>,
        tokio::task::JoinHandle<()>,
    ) {
        let (tx, rx) = watch::channel(None);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let task = tokio::spawn(async move {
            axum::serve(
                listener,
                router(ServerState {
                    token: "secret".into(),
                    session_id: "session".into(),
                    sample_interval_ms: 1000,
                    samples: rx,
                }),
            )
            .await
            .unwrap();
        });
        (format!("ws://{addr}/ws"), tx, task)
    }
    #[tokio::test]
    async fn auth_gates_samples_and_version() {
        let (url, _, task) = start().await;
        for (version, token, code) in [
            (1, "wrong", "authentication_failed"),
            (99, "secret", "incompatible_version"),
        ] {
            let (mut ws, _) = connect_async(&url).await.unwrap();
            assert!(tokio::time::timeout(Duration::from_millis(100), ws.next())
                .await
                .is_err());
            ws.send(ClientWs::Text(
                serde_json::json!({"type":"authenticate","version":version,"token":token})
                    .to_string()
                    .into(),
            ))
            .await
            .unwrap();
            let text = ws.next().await.unwrap().unwrap().into_text().unwrap();
            assert!(text.contains(code));
        }
        task.abort();
    }
    #[tokio::test]
    async fn current_sample_and_latest_only() {
        let (url, tx, task) = start().await;
        let ServerMessage::Sample { mut sample } =
            serde_json::from_str(include_str!("../../../schemas/example.json")).unwrap()
        else {
            panic!()
        };
        for seq in 0..50 {
            sample.sequence = seq;
            tx.send(Some(sample.clone())).unwrap();
        }
        let (mut ws, _) = connect_async(&url).await.unwrap();
        ws.send(ClientWs::Text(
            r#"{"type":"authenticate","version":1,"token":"secret"}"#.into(),
        ))
        .await
        .unwrap();
        assert!(ws
            .next()
            .await
            .unwrap()
            .unwrap()
            .into_text()
            .unwrap()
            .contains("welcome"));
        let text = ws.next().await.unwrap().unwrap().into_text().unwrap();
        let ServerMessage::Sample { sample } = serde_json::from_str(&text).unwrap() else {
            panic!()
        };
        assert_eq!(sample.sequence, 49);
        task.abort();
    }
}
