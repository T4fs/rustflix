//! Getting FFmpeg with one click on Windows, through the package manager that comes with the system.

use crate::state::App;
use std::{path::PathBuf, process::Stdio, time::Duration};
use tracing::{info, warn};

/// A build of the FFmpeg project's recommended packager, checked by winget against a known fingerprint.
const PACKAGE: &str = "Gyan.FFmpeg.Essentials";
const LIMIT: Duration = Duration::from_secs(20 * 60);

#[derive(Debug, Clone, Default, PartialEq)]
pub enum Install {
    #[default]
    Idle,
    Running,
    Failed(String),
}

/// The entry in WindowsApps is a special link: it can be started, but opening it as a file fails.
pub fn winget() -> Option<PathBuf> {
    let path = PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join(r"Microsoft\WindowsApps\winget.exe");
    (cfg!(windows) && std::fs::symlink_metadata(&path).is_ok()).then_some(path)
}

/// Starts the installation, unless it is already under way. The page asks for the state while it runs.
pub fn start(app: &App) {
    let Some(winget) = winget() else {
        app.set_install(Install::Failed("Windows has no package manager (winget) here".into()));
        return;
    };
    if app.install() == Install::Running {
        return;
    }
    app.set_install(Install::Running);
    let app = app.clone();
    tokio::spawn(async move {
        info!("Installing {PACKAGE} with winget");
        let work = super::ffmpeg::command(&winget)
            .args(["install", "--id", PACKAGE, "--exact", "--source", "winget", "--silent"])
            .args(["--accept-source-agreements", "--accept-package-agreements", "--disable-interactivity"])
            .stdout(Stdio::piped())
            .output();
        let result = tokio::time::timeout(LIMIT, work).await;
        app.find_tools().await;
        let state = if app.tools().ffmpeg.is_some() {
            app.measure_tools().await;
            Install::Idle
        } else {
            let said = match result {
                Ok(Ok(out)) => last_words(&String::from_utf8_lossy(&out.stdout)),
                Ok(Err(e)) => e.to_string(),
                Err(_) => "It took too long".into(),
            };
            warn!("FFmpeg could not be installed: {said}");
            Install::Failed(said)
        };
        app.set_install(state);
    });
}

/// The last line with words in it; winget also draws progress bars.
fn last_words(text: &str) -> String {
    let wordy = |l: &&str| l.chars().filter(|c| c.is_alphabetic()).count() > 8;
    text.split(['\n', '\r']).map(str::trim).rfind(wordy).unwrap_or("winget gave no reason").chars().take(200).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reason_of_a_failed_installation() {
        assert_eq!(last_words("Found FFmpeg\r\n  ██████  12 MB / 90 MB\r\nInstaller hash does not match.\r\n   - \r\n"), "Installer hash does not match.");
        assert_eq!(last_words("\r\n"), "winget gave no reason");
    }
}
