use anyhow::Result;
use clap::Parser;
use hud_agent::{
    collector::Collector,
    server::{router, ServerState},
    token,
};
use std::{net::SocketAddr, path::PathBuf, time::Duration};
use tokio::sync::watch;

#[derive(Parser)]
#[command(
    version,
    about = "Linux performance collector and authenticated HUD stream"
)]
struct Args {
    #[arg(long, default_value = "0.0.0.0:47631")]
    bind: SocketAddr,
    #[arg(long)]
    token_file: Option<PathBuf>,
    #[arg(long, default_value_t = 1000, value_parser = clap::value_parser!(u32).range(250..=2000))]
    interval_ms: u32,
    #[arg(long)]
    print_token: bool,
}
#[tokio::main]
async fn main() -> Result<()> {
    let args = Args::parse();
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".config")
        });
    let path = args
        .token_file
        .unwrap_or_else(|| config.join("performance-hud/agent-token"));
    let token = token::load_or_create(&path)?;
    if args.print_token {
        println!("{token}");
        return Ok(());
    }
    let session_id = uuid::Uuid::new_v4().to_string();
    let (tx, rx) = watch::channel(None);
    let mut collector = Collector::new();
    let session = session_id.clone();
    let interval = args.interval_ms;
    std::thread::spawn(move || {
        let mut seq = 0;
        loop {
            let started = std::time::Instant::now();
            let sample = collector.sample(&session, seq);
            if tx.send(Some(sample)).is_err() {
                break;
            }
            seq += 1;
            std::thread::sleep(
                Duration::from_millis(interval.into()).saturating_sub(started.elapsed()),
            );
        }
    });
    let listener = tokio::net::TcpListener::bind(args.bind).await?;
    eprintln!(
        "Performance HUD: http://{} · token file: {}",
        listener.local_addr()?,
        path.display()
    );
    axum::serve(
        listener,
        router(ServerState {
            token,
            session_id,
            sample_interval_ms: args.interval_ms,
            samples: rx,
        }),
    )
    .with_graceful_shutdown(async {
        let _ = tokio::signal::ctrl_c().await;
    })
    .await?;
    Ok(())
}
