use rustflix::{
    config::Config,
    discovery,
    server::{Server, StartError, tie_children_to_this_process},
    state::App,
};
use std::process::ExitCode;
use tracing_subscriber::EnvFilter;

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
    println!("  Other devices  {lan}");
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

async fn run() -> Result<(), StartError> {
    tie_children_to_this_process();
    let server = Server::start(Config::load()).await?;
    let (app, port, mdns) = (server.app.clone(), server.port, server.announced());
    // The page is ready at once; the lines about FFmpeg wait until its speed is known.
    println!("Rustflix is ready at http://localhost:{port}");
    tokio::spawn(async move {
        app.tools_measured().await;
        banner(&app, port, mdns);
    });
    server.run(stop_signal()).await
}
