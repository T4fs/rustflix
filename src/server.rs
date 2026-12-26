//! Starting and stopping the server. The console program, the Windows app and the phone app all use this.

use crate::{
    config::Config,
    db::Db,
    discovery::{self, Mdns},
    router, spawn_reaper,
    state::App,
};
use std::{future::Future, net::SocketAddr};
use tokio::net::TcpListener;
use tracing::{info, warn};

pub type StartError = Box<dyn std::error::Error + Send + Sync>;

/// If Rustflix is killed, Windows also ends the FFmpeg and browser processes it started.
#[cfg(windows)]
pub fn tie_children_to_this_process() {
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
pub fn tie_children_to_this_process() {}

pub struct Server {
    pub app: App,
    pub port: u16,
    listener: TcpListener,
    mdns: Option<Mdns>,
}

impl Server {
    /// Takes the port, opens the database and looks for FFmpeg. Measuring the encoders takes seconds, so that goes on in
    /// the background while the first pages are already served.
    pub async fn start(cfg: Config) -> Result<Self, StartError> {
        let listener = TcpListener::bind((cfg.host.as_str(), cfg.port))
            .await
            .map_err(|e| format!("port {} is not available ({e}). Set RUSTFLIX_PORT to use another one", cfg.port))?;
        Self::start_on(cfg, listener).await
    }

    pub async fn start_on(cfg: Config, listener: TcpListener) -> Result<Self, StartError> {
        if cfg.in_synced_folder() {
            warn!("The data folder is inside a synced folder (OneDrive or similar). Set RUSTFLIX_DATA_DIR in rustflix.env to move it.");
        }
        let port = listener.local_addr()?.port();
        // Leftovers of a previous run that did not end cleanly.
        for dir in [cfg.hls_dir(), cfg.browser_dir(), cfg.cache_dir.join("tmp")] {
            let _ = std::fs::remove_dir_all(dir);
        }
        let db = Db::open(&cfg.db_path())?;
        let use_mdns = cfg.mdns;
        let app = App::new(cfg, db)?;
        app.set_port(port);
        app.find_tools().await;
        spawn_reaper(&app);
        crate::learn::spawn(&app);
        let ip = discovery::lan_ip();
        let mdns = if use_mdns { Mdns::announce(ip, port) } else { None };
        if let Some(m) = &mdns {
            m.meet(&app, ip, port);
        }
        Ok(Self { app, port, listener, mdns })
    }

    pub fn announced(&self) -> bool {
        self.mdns.is_some()
    }

    /// Answers requests until `stop` resolves, then ends every conversion.
    pub async fn run(self, stop: impl Future<Output = ()>) -> Result<(), StartError> {
        let measuring = self.app.clone();
        tokio::spawn(async move { measuring.measure_tools().await });
        let service = router(&self.app).into_make_service_with_connect_info::<SocketAddr>();
        tokio::select! {
            r = axum::serve(self.listener, service) => r?,
            () = stop => info!("Stopping"),
        }
        if let Some(m) = self.mdns {
            m.stop();
        }
        self.app.transcoder.shutdown().await;
        let _ = std::fs::remove_dir_all(self.app.cfg.hls_dir());
        Ok(())
    }
}
