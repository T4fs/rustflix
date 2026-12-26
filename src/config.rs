//! Startup configuration: environment variables, optionally pre-loaded from `rustflix.env`.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

#[derive(Debug, Clone)]
pub struct Config {
    pub host: String,
    pub port: u16,
    /// Holds `rustflix.db`.
    pub data_dir: PathBuf,
    /// Images, thumbnails and temporary HLS segments (can be deleted at any time).
    pub cache_dir: PathBuf,
    pub mdns: bool,
    /// Where the folder picker starts. Empty means the usual places of this system. The phone app names its storage here.
    pub folders: Vec<PathBuf>,
}

/// Parses `KEY=VALUE` lines; `#` starts a comment line and surrounding quotes are dropped.
pub fn parse_env_file(text: &str) -> HashMap<String, String> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .filter_map(|l| l.split_once('='))
        .map(|(k, v)| (k.trim().to_string(), v.trim().trim_matches('"').to_string()))
        .collect()
}

impl Config {
    pub fn load() -> Self {
        Self::load_from(&[PathBuf::from("rustflix.env")], "data".into())
    }

    /// For an app that is started with a double click: the settings file may also lie beside the program, and without one
    /// the data goes to `home`.
    pub fn load_from(files: &[PathBuf], home: PathBuf) -> Self {
        let file = files.iter().find_map(|f| std::fs::read_to_string(f).ok()).map(|t| parse_env_file(&t)).unwrap_or_default();
        let home = home.to_string_lossy().into_owned();
        Self::from_lookup(|key| {
            let set = std::env::var(key).ok().or_else(|| file.get(key).cloned());
            set.or_else(|| (key == "RUSTFLIX_DATA_DIR").then(|| home.clone()))
        })
    }

    fn from_lookup(get: impl Fn(&str) -> Option<String>) -> Self {
        let get = |k: &str| get(k).filter(|v| !v.trim().is_empty());
        let data_dir = get("RUSTFLIX_DATA_DIR").map_or_else(|| PathBuf::from("data"), PathBuf::from);
        let cache_dir = get("RUSTFLIX_CACHE_DIR").map_or_else(|| data_dir.join("cache"), PathBuf::from);
        Self {
            host: get("RUSTFLIX_HOST").unwrap_or_else(|| "0.0.0.0".into()),
            port: get("RUSTFLIX_PORT").and_then(|p| p.parse().ok()).unwrap_or(8080),
            data_dir,
            cache_dir,
            folders: get("RUSTFLIX_FOLDERS").map(|f| std::env::split_paths(&f).collect()).unwrap_or_default(),
            mdns: get("RUSTFLIX_MDNS").is_none_or(|v| !matches!(v.to_lowercase().as_str(), "0" | "false" | "off")),
        }
    }

    pub fn images_dir(&self) -> PathBuf {
        self.cache_dir.join("images")
    }

    pub fn hls_dir(&self) -> PathBuf {
        self.cache_dir.join("hls")
    }

    pub fn browser_dir(&self) -> PathBuf {
        self.cache_dir.join("browser")
    }

    pub fn db_path(&self) -> PathBuf {
        self.data_dir.join("rustflix.db")
    }

    /// OneDrive uploading a live SQLite file or HLS segments causes locks and wasted bandwidth.
    pub fn in_synced_folder(&self) -> bool {
        let full = std::path::absolute(&self.data_dir).unwrap_or_else(|_| self.data_dir.clone());
        has_sync_component(&full)
    }
}

fn has_sync_component(path: &Path) -> bool {
    path.components().any(|c| {
        let c = c.as_os_str().to_string_lossy().to_lowercase();
        c.starts_with("onedrive") || c == "dropbox" || c == "google drive"
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn env_file_and_defaults() {
        let m = parse_env_file("# note\nRUSTFLIX_PORT=9000\n\nRUSTFLIX_DATA_DIR=\"D:/x y\"\nbad line\n");
        let c = Config::from_lookup(|k| m.get(k).cloned());
        assert_eq!(c.port, 9000);
        assert_eq!(c.data_dir, PathBuf::from("D:/x y"));
        assert_eq!(c.cache_dir, PathBuf::from("D:/x y").join("cache"));
        let d = Config::from_lookup(|_| None);
        assert_eq!((d.host.as_str(), d.port, d.mdns), ("0.0.0.0", 8080, true));
        assert_eq!(d.db_path(), PathBuf::from("data").join("rustflix.db"));
    }

    #[test]
    fn detects_synced_folders() {
        assert!(has_sync_component(Path::new("/home/a/OneDrive - Work/x")));
        assert!(!has_sync_component(Path::new("/home/a/videos")));
    }
}
