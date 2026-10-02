use anyhow::{Context, Result};
use futures_util::{SinkExt, StreamExt};
use hud_protocol::{ClientMessage, ConnectionStatus, Sample, ServerMessage, ViewerConfig, VERSION};
use std::{fs, io::Write, os::unix::fs::PermissionsExt, path::Path, time::Duration};
use tokio::time::Instant;
use tokio_tungstenite::tungstenite::{protocol::WebSocketConfig, Message};
use url::Url;

#[derive(Debug, Clone)]
pub enum ClientEvent {
    Metrics(Sample),
    Status(ConnectionStatus),
}
fn status(state: &str, message: &str, retry_in_ms: Option<u32>) -> ClientEvent {
    ClientEvent::Status(ConnectionStatus {
        state: state.into(),
        message: message.into(),
        retry_in_ms,
    })
}
pub fn normalize_address(input: &str) -> Result<String> {
    let input = input.trim();
    anyhow::ensure!(!input.is_empty(), "请输入电脑地址");
    let input = if input.contains("://") {
        input.to_string()
    } else {
        format!("ws://{input}")
    };
    let mut url = Url::parse(&input).context("地址格式不正确")?;
    let scheme = match url.scheme() {
        "http" | "ws" => "ws",
        "https" | "wss" => "wss",
        _ => anyhow::bail!("仅支持 HTTP 或 WebSocket 地址"),
    };
    anyhow::ensure!(
        url.host_str().is_some()
            && url.username().is_empty()
            && url.password().is_none()
            && url.query().is_none()
            && url.fragment().is_none(),
        "地址不能包含账户、查询参数或片段"
    );
    anyhow::ensure!(
        matches!(url.path(), "" | "/" | "/ws"),
        "地址路径应为 /ws 或留空"
    );
    if scheme == "ws" && url.port().is_none() {
        url.set_port(Some(47631))
            .map_err(|_| anyhow::anyhow!("端口无效"))?;
    }
    url.set_scheme(scheme)
        .map_err(|_| anyhow::anyhow!("地址协议无效"))?;
    url.set_path("/ws");
    Ok(url.to_string())
}
pub fn validate_config(config: &ViewerConfig, connecting: bool) -> Result<()> {
    anyhow::ensure!(
        config.font_scale.is_finite() && (0.8..=1.5).contains(&config.font_scale),
        "字号应在 80%–150% 之间"
    );
    anyhow::ensure!(
        config.gpu_id.len() <= 256 && config.network_id.len() <= 256,
        "设备标识过长"
    );
    anyhow::ensure!(config.address.len() <= 2048, "地址过长");
    if connecting || !config.address.is_empty() {
        normalize_address(&config.address)?;
    }
    if connecting || !config.token.is_empty() {
        anyhow::ensure!(
            config.token.len() == 64 && config.token.bytes().all(|c| c.is_ascii_hexdigit()),
            "令牌应为 64 位十六进制字符串"
        );
    }
    Ok(())
}
pub fn load_config(path: &Path) -> Result<ViewerConfig> {
    if !path.exists() {
        return Ok(ViewerConfig::default());
    }
    fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
    let config: ViewerConfig = serde_json::from_str(&fs::read_to_string(path)?)?;
    validate_config(&config, false)?;
    Ok(config)
}
pub fn save_config(path: &Path, config: &ViewerConfig) -> Result<()> {
    validate_config(config, false)?;
    let parent = path.parent().context("missing config directory")?;
    fs::create_dir_all(parent)?;
    let mut file = tempfile::NamedTempFile::new_in(parent)?;
    file.as_file()
        .set_permissions(fs::Permissions::from_mode(0o600))?;
    file.write_all(serde_json::to_string_pretty(config)?.as_bytes())?;
    file.as_file().sync_all()?;
    file.persist(path)?;
    fs::File::open(parent)?.sync_all()?;
    Ok(())
}
pub fn retry_delay_ms(attempt: u32, random: f64) -> u32 {
    let base = [1000, 2000, 4000, 8000, 16000, 30000][attempt.min(5) as usize];
    (base as f64 * (0.85 + random.clamp(0.0, 1.0) * 0.3)) as u32
}
/// Cancellation is owned by the caller: aborting this future drops the socket and retry timer.
pub async fn run(config: ViewerConfig, emit: impl Fn(ClientEvent) + Send + Sync + 'static) {
    if let Err(e) = validate_config(&config, true) {
        emit(status("error", &e.to_string(), None));
        return;
    }
    let address = normalize_address(&config.address).expect("validated address");
    let mut attempt = 0;
    loop {
        emit(status("connecting", "正在连接电脑", None));
        let mut received_sample = false;
        let mut fatal = false;
        let connection = tokio::time::timeout(
            Duration::from_secs(8),
            tokio_tungstenite::connect_async_with_config(
                &address,
                Some(
                    WebSocketConfig::default()
                        .max_message_size(Some(262144))
                        .max_frame_size(Some(262144)),
                ),
                false,
            ),
        )
        .await;
        if let Ok(Ok((mut ws, _))) = connection {
            let auth = serde_json::to_string(&ClientMessage::Authenticate {
                version: VERSION,
                token: config.token.clone(),
            })
            .unwrap();
            if matches!(
                tokio::time::timeout(Duration::from_secs(5), ws.send(Message::Text(auth.into())))
                    .await,
                Ok(Ok(()))
            ) {
                let mut last_sample = Instant::now();
                let mut welcomed: Option<String> = None;
                let mut last_sequence = None;
                let mut timer = tokio::time::interval(Duration::from_secs(1));
                let mut stale = false;
                loop {
                    tokio::select! {
                        message=ws.next()=>match message {
                            Some(Ok(Message::Text(text)))=>{
                                let Ok(message)=serde_json::from_str::<ServerMessage>(&text) else {emit(status("incompatible_version","电脑返回的数据格式不兼容",None));fatal=true;break;};
                                match message {
                                    ServerMessage::Welcome{version,session_id,..}=>{
                                        if version!=VERSION {emit(status("incompatible_version","协议版本不兼容",None));fatal=true;break;}
                                        welcomed=Some(session_id);
                                    },
                                    ServerMessage::Sample{sample}=>{
                                        if sample.version!=VERSION || welcomed.as_ref()!=Some(&sample.session_id) {emit(status("incompatible_version","样本版本或会话不兼容",None));fatal=true;break;}
                                        if last_sequence.is_some_and(|old|sample.sequence<=old) {continue;}
                                        last_sequence=Some(sample.sequence); last_sample=Instant::now(); stale=false; received_sample=true;
                                        emit(status("live","实时连接",None)); emit(ClientEvent::Metrics(sample));
                                    },
                                    ServerMessage::Error{code,..}=>{emit(status(&code,match code.as_str(){"authentication_failed"=>"令牌错误，请修改连接设置","incompatible_version"=>"协议版本不兼容，请更新应用",_=>"电脑拒绝了连接"},None));fatal=true;break;},
                                }
                            },
                            Some(Ok(Message::Ping(data)))=>{if !matches!(tokio::time::timeout(Duration::from_secs(2),ws.send(Message::Pong(data))).await,Ok(Ok(()))) {break;}},
                            Some(Ok(Message::Close(_)))|Some(Err(_))|None=>break,
                            _=>{},
                        },
                        _=timer.tick()=>{
                            let elapsed=last_sample.elapsed();
                            if elapsed>=Duration::from_secs(5) && !stale {emit(status("stale","数据已过期",None));stale=true;}
                            if elapsed>=Duration::from_secs(8) {break;}
                        }
                    }
                }
            }
        }
        if fatal {
            return;
        }
        if received_sample {
            attempt = 0;
        }
        let delay = retry_delay_ms(attempt, rand::random::<f64>());
        attempt = attempt.saturating_add(1);
        emit(status("reconnecting", "连接中断，正在重试", Some(delay)));
        tokio::time::sleep(Duration::from_millis(delay.into())).await;
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn addresses_are_normalized_and_restricted() {
        assert_eq!(
            normalize_address("192.168.1.2").unwrap(),
            "ws://192.168.1.2:47631/ws"
        );
        assert_eq!(
            normalize_address("http://pc:47631/").unwrap(),
            "ws://pc:47631/ws"
        );
        assert_eq!(
            normalize_address("[::1]:47631").unwrap(),
            "ws://[::1]:47631/ws"
        );
        for s in [
            "file:///etc/passwd",
            "ws://user:pass@pc",
            "ws://pc/ws?token=secret",
            "ws://pc/other",
        ] {
            assert!(normalize_address(s).is_err());
        }
    }
    #[test]
    fn config_is_private_and_persistent() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("config.json");
        let c = ViewerConfig {
            address: "pc".into(),
            token: "a".repeat(64),
            theme: hud_protocol::Theme::Light,
            ..Default::default()
        };
        save_config(&p, &c).unwrap();
        assert_eq!(load_config(&p).unwrap(), c);
        assert_eq!(fs::metadata(p).unwrap().permissions().mode() & 0o777, 0o600);
    }
    #[test]
    fn bounded_backoff() {
        assert_eq!(retry_delay_ms(0, 0.5), 1000);
        assert_eq!(retry_delay_ms(4, 0.5), 16000);
        assert_eq!(retry_delay_ms(100, 0.5), 30000);
    }
    #[tokio::test]
    async fn fatal_auth_or_version_stops_native_client_without_metrics() {
        use tokio_tungstenite::accept_async;
        for (reply, expected) in [
            (
                ServerMessage::Error {
                    code: "authentication_failed".into(),
                    message: "Invalid access token".into(),
                },
                "authentication_failed",
            ),
            (
                ServerMessage::Welcome {
                    version: 99,
                    session_id: "incompatible".into(),
                    sample_interval_ms: 1000,
                },
                "incompatible_version",
            ),
        ] {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr = listener.local_addr().unwrap();
            let server = tokio::spawn(async move {
                let (stream, _) = listener.accept().await.unwrap();
                let mut socket = accept_async(stream).await.unwrap();
                let auth = socket.next().await.unwrap().unwrap().into_text().unwrap();
                assert!(matches!(
                    serde_json::from_str::<ClientMessage>(&auth).unwrap(),
                    ClientMessage::Authenticate {
                        version: VERSION,
                        ..
                    }
                ));
                socket
                    .send(Message::Text(serde_json::to_string(&reply).unwrap().into()))
                    .await
                    .unwrap();
            });
            let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
            tokio::time::timeout(
                Duration::from_secs(3),
                run(
                    ViewerConfig {
                        address: addr.to_string(),
                        token: "a".repeat(64),
                        ..Default::default()
                    },
                    move |event| {
                        tx.send(event).unwrap();
                    },
                ),
            )
            .await
            .unwrap();
            let mut states = Vec::new();
            while let Some(event) = rx.recv().await {
                match event {
                    ClientEvent::Status(s) => states.push(s.state),
                    ClientEvent::Metrics(_) => panic!("unauthenticated metrics"),
                }
            }
            assert_eq!(states, ["connecting", expected]);
            server.await.unwrap();
        }
    }
    #[tokio::test]
    async fn connects_and_recovers_after_server_restart() {
        use hud_agent::server::{router, ServerState};
        use tokio::sync::{mpsc, watch};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let ServerMessage::Sample { mut sample } =
            serde_json::from_str(include_str!("../../../schemas/example.json")).unwrap()
        else {
            panic!()
        };
        sample.session_id = "first".into();
        let (tx, rx) = watch::channel(Some(sample.clone()));
        let server = tokio::spawn(async move {
            axum::serve(
                listener,
                router(ServerState {
                    token: "a".repeat(64),
                    session_id: "first".into(),
                    sample_interval_ms: 1000,
                    samples: rx,
                }),
            )
            .await
            .unwrap();
        });
        let (event_tx, mut events) = mpsc::unbounded_channel();
        let client = tokio::spawn(run(
            ViewerConfig {
                address: format!("{addr}"),
                token: "a".repeat(64),
                ..Default::default()
            },
            move |e| {
                let _ = event_tx.send(e);
            },
        ));
        let first = tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                if let Some(ClientEvent::Metrics(s)) = events.recv().await {
                    break s;
                }
            }
        })
        .await
        .unwrap();
        assert_eq!(first.session_id, "first");
        server.abort();
        drop(tx);
        tokio::time::sleep(Duration::from_millis(100)).await;
        sample.session_id = "second".into();
        sample.sequence = 0;
        let (_tx, rx) = watch::channel(Some(sample));
        let listener = tokio::net::TcpListener::bind(addr).await.unwrap();
        let server = tokio::spawn(async move {
            axum::serve(
                listener,
                router(ServerState {
                    token: "a".repeat(64),
                    session_id: "second".into(),
                    sample_interval_ms: 1000,
                    samples: rx,
                }),
            )
            .await
            .unwrap();
        });
        let second = tokio::time::timeout(Duration::from_secs(15), async {
            loop {
                if let Some(ClientEvent::Metrics(s)) = events.recv().await {
                    if s.session_id == "second" {
                        break s;
                    }
                }
            }
        })
        .await
        .unwrap();
        assert_eq!(second.sequence, 0);
        client.abort();
        server.abort();
    }
}
