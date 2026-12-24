use rustflix::{
    config::Config,
    db::Db,
    discovery::{self, Mdns},
    router, spawn_reaper,
    state::App,
};
use std::{net::SocketAddr, process::ExitCode};
use tokio::net::TcpListener;
use tracing::{info, warn};
use tracing_subscriber::EnvFilter;

/// If Rustflix is killed, Windows also ends the FFmpeg and browser processes it started.
#[cfg(windows)]
fn tie_children_to_this_process() {
    let tie = || -> Result<(), win32job::JobError> {
        let mut limits = win32job::ExtendedLimitInfo::new();
        limits.limit_kill_on_job_close();
        let job = win32job::Job::create_with_limit_info(&limits)?;
        job.assign_current_process()?;
        // Closing the handle would end this process too; the system closes it at exit.
        std::mem::forget(job);
        Ok(())
    };
    if let Err(e) = tie() {
        warn!("Child processes may survive a crash: {e}");
    }
}

#[cfg(not(windows))]
fn tie_children_to_this_process() {}

async fn stop_signal() {
    #[cfg(windows)]
    {
        use tokio::signal::windows;
        let (Ok(mut close), Ok(mut brk), Ok(mut off)) = (windows::ctrl_close(), windows::ctrl_break(), windows::ctrl_shutdown()) else {
            let _ = tokio::signal::ctrl_c().await;
            return;
        };
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {}
            _ = close.recv() => {}
            _ = brk.recv() => {}
            _ = off.recv() => {}
        }
    }
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        match signal(SignalKind::terminate()) {
            Ok(mut term) => {
                tokio::select! {
                    _ = tokio::signal::ctrl_c() => {}
                    _ = term.recv() => {}
                }
            }
            Err(_) => {
                let _ = tokio::signal::ctrl_c().await;
            }
        }
    }
}

fn banner(app: &App, port: u16, mdns: bool) {
    let lan = discovery::lan_ip().map_or_else(|| "not connected to a network".to_string(), |ip| format!("http://{ip}:{port}"));
    let tools = app.tools();
    let ffmpeg = match (&tools.ffmpeg, &tools.ffmpeg_version) {
        (Some(_), v) => format!("{} ({}, {:.1}x real time)", v.as_deref().unwrap_or("found"), tools.encoder, tools.speed),
        _ => "not found - only H.264/AAC MP4 will play".into(),
    };
    let browser = if cfg!(feature = "sniffer") {
        tools.browser.as_ref().and_then(|b| b.file_stem()).map_or_else(|| "no Chrome, Edge or Brave found".to_string(), |n| format!("ready ({})", n.to_string_lossy()))
    } else {
        "not included in this build".into()
    };
    let line = "-".repeat(58);
    println!("\n{line}\n  RUSTFLIX {}\n{line}", env!("CARGO_PKG_VERSION"));
    println!("  This PC        http://localhost:{port}");
    println!("  iPad (Safari)  {lan}");
    if mdns {
        println!("  mDNS           http://rustflix.local:{port}");
    }
    println!("  FFmpeg         {ffmpeg}\n  Sniffer        {browser}\n{line}\n  Press Ctrl+C to stop.\n");
}

#[tokio::main]
async fn main() -> ExitCode {
    let filter = EnvFilter::try_from_env("RUSTFLIX_LOG").unwrap_or_else(|_| EnvFilter::new("rustflix=info,warn,chromiumoxide=off"));
    tracing_subscriber::fmt().with_env_filter(filter).with_target(false).init();
    match run().await {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("Rustflix could not start: {e}");
            ExitCode::FAILURE
        }
    }
}

async fn run() -> Result<(), Box<dyn std::error::Error>> {
    tie_children_to_this_process();
    let cfg = Config::load();
    if cfg.in_synced_folder() {
        warn!("The data folder is inside a synced folder (OneDrive or similar). Set RUSTFLIX_DATA_DIR in rustflix.env to move it.");
    }
    let listener = TcpListener::bind((cfg.host.as_str(), cfg.port))
        .await
        .map_err(|e| format!("port {} is not available ({e}). Set RUSTFLIX_PORT to use another one", cfg.port))?;
    let port = listener.local_addr()?.port();

    // Leftovers of a previous run that did not end cleanly.
    for dir in [cfg.hls_dir(), cfg.browser_dir(), cfg.cache_dir.join("tmp")] {
        let _ = std::fs::remove_dir_all(dir);
    }
    let db = Db::open(&cfg.db_path())?;
    let use_mdns = cfg.mdns;
    let app = App::new(cfg, db)?;
    app.set_port(port);
    app.detect_tools().await;
    spawn_reaper(&app);

    let mdns = if use_mdns { discovery::lan_ip().and_then(|ip| Mdns::announce(ip, port)) } else { None };
    banner(&app, port, mdns.is_some());

    let service = router(&app).into_make_service_with_connect_info::<SocketAddr>();
    tokio::select! {
        r = axum::serve(listener, service) => r?,
        () = stop_signal() => info!("Stopping"),
    }
    if let Some(m) = mdns {
        m.stop();
    }
    app.transcoder.shutdown().await;
    let _ = std::fs::remove_dir_all(app.cfg.hls_dir());
    Ok(())
}
