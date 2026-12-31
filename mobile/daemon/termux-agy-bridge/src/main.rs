use std::env;
use std::fs;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use termux_agy_bridge::acp::AcpSupervisor;
use termux_agy_bridge::fs_browse::default_allowed_roots;
use termux_agy_bridge::server::{build_router, AppState};
use termux_agy_bridge::state::BridgeEvent;
use tokio::net::TcpListener;
use tokio::sync::broadcast;

fn parse_args() -> (String, PathBuf, PathBuf, Option<PathBuf>) {
    let home = env::var("HOME").unwrap_or_else(|_| "/data/data/com.termux/files/home".to_string());
    let base_dir = PathBuf::from(&home).join(".termux-agy");

    let mut bind_addr = "127.0.0.1:49220".to_string();
    let mut token_file = base_dir.join("token");
    let mut agy_bin = PathBuf::from("agy");
    let mut pid_file = Some(base_dir.join("bridge.pid"));

    let args: Vec<String> = env::args().collect();
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--bind" if i + 1 < args.len() => {
                bind_addr = args[i + 1].clone();
                i += 2;
            }
            "--token-file" if i + 1 < args.len() => {
                token_file = PathBuf::from(&args[i + 1]);
                i += 2;
            }
            "--agy-bin" if i + 1 < args.len() => {
                agy_bin = PathBuf::from(&args[i + 1]);
                i += 2;
            }
            "--pid-file" if i + 1 < args.len() => {
                pid_file = Some(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            "--no-pid" => {
                pid_file = None;
                i += 1;
            }
            _ => i += 1,
        }
    }

    (bind_addr, token_file, agy_bin, pid_file)
}

fn load_token(token_file: &Path) -> Vec<u8> {
    let raw = fs::read_to_string(token_file).unwrap_or_else(|e| {
        eprintln!(
            "ERROR: cannot read bearer token file `{}`: {e}",
            token_file.display()
        );
        std::process::exit(1);
    });
    let trimmed = raw.trim();
    if trimmed.len() < 16 {
        eprintln!("ERROR: bearer token too short; refusing to start.");
        std::process::exit(1);
    }
    trimmed.as_bytes().to_vec()
}

#[tokio::main]
async fn main() {
    let (bind_str, token_file, agy_bin, pid_file) = parse_args();
    let addr: SocketAddr = bind_str.parse().unwrap_or_else(|e| {
        eprintln!("ERROR: invalid bind address `{bind_str}`: {e}");
        std::process::exit(1);
    });
    if !addr.ip().is_loopback() {
        eprintln!("ERROR: refusing non-loopback bind `{addr}`; strictly 127.0.0.1/::1 allowed.");
        std::process::exit(1);
    }

    let token = Arc::new(load_token(&token_file));
    let (events_tx, _) = broadcast::channel::<BridgeEvent>(512);
    let supervisor = AcpSupervisor::spawn(agy_bin, events_tx.clone());
    let state = AppState {
        supervisor: supervisor.clone(),
        token,
        allowed_roots: Arc::new(default_allowed_roots()),
        events_tx,
    };

    let listener = TcpListener::bind(addr).await.unwrap_or_else(|e| {
        eprintln!("ERROR: failed binding {addr}: {e}");
        std::process::exit(1);
    });

    if let Some(ref pf) = pid_file {
        if let Some(parent) = pf.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let _ = fs::write(pf, format!("{}\n", std::process::id()));
    }

    eprintln!(
        "termux-agy-bridge {} listening on http://{}",
        env!("CARGO_PKG_VERSION"),
        listener.local_addr().unwrap()
    );

    let app = build_router(state);
    let server = axum::serve(listener, app).with_graceful_shutdown(shutdown_signal());
    if let Err(e) = server.await {
        eprintln!("bridge server error: {e}");
    }

    supervisor.shutdown().await;
    if let Some(ref pf) = pid_file {
        let _ = fs::remove_file(pf);
    }
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let term = async {
        if let Ok(mut sig) =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        {
            sig.recv().await;
        } else {
            std::future::pending::<()>().await;
        }
    };
    #[cfg(not(unix))]
    let term = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {}
        _ = term => {}
    }
}
