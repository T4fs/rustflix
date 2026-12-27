//! SQLite (WAL) persistence. Every query is tiny, so one connection behind a mutex is enough.

use crate::error::{AppError, Result};
use rusqlite::{Connection as Sqlite, OptionalExtension, Row, params};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::Value;
use std::{
    path::Path,
    sync::{Mutex, MutexGuard},
    time::{SystemTime, UNIX_EPOCH},
};

pub fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS connections (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL,
    kind TEXT NOT NULL,
    base_url TEXT NOT NULL,
    blueprint_json TEXT NOT NULL,
    enabled INTEGER NOT NULL DEFAULT 1,
    priority INTEGER NOT NULL DEFAULT 0,
    last_status TEXT,
    last_checked_at INTEGER,
    created_at INTEGER NOT NULL,
    shared INTEGER NOT NULL DEFAULT 1
);
CREATE TABLE IF NOT EXISTS local_libraries (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL,
    folder_path TEXT NOT NULL UNIQUE,
    media_type TEXT NOT NULL,
    last_scanned_at INTEGER
);
CREATE TABLE IF NOT EXISTS local_items (
    id TEXT PRIMARY KEY,
    library_id INTEGER NOT NULL REFERENCES local_libraries(id) ON DELETE CASCADE,
    path TEXT NOT NULL,
    group_key TEXT NOT NULL,
    title TEXT NOT NULL,
    episode_title TEXT,
    season INTEGER,
    episode INTEGER,
    year INTEGER,
    size INTEGER NOT NULL,
    mtime INTEGER NOT NULL,
    poster_path TEXT,
    added_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS local_items_group ON local_items(library_id, group_key);
CREATE TABLE IF NOT EXISTS local_meta (
    library_id INTEGER NOT NULL REFERENCES local_libraries(id) ON DELETE CASCADE,
    group_key TEXT NOT NULL,
    meta_json TEXT NOT NULL,
    PRIMARY KEY (library_id, group_key)
);
CREATE TABLE IF NOT EXISTS settings (
    key TEXT PRIMARY KEY,
    value_json TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS profiles (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL,
    avatar TEXT NOT NULL,
    created_at INTEGER NOT NULL
);
INSERT INTO profiles (id, name, avatar, created_at) SELECT 1, 'Me', 'star', 0 WHERE NOT EXISTS (SELECT 1 FROM profiles);
";

/// What belongs to one person.
const PERSONAL: &str = "
CREATE TABLE IF NOT EXISTS watch_progress (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    profile_id INTEGER NOT NULL REFERENCES profiles(id) ON DELETE CASCADE,
    source_id TEXT NOT NULL,
    item_id TEXT NOT NULL,
    episode_id TEXT NOT NULL DEFAULT '',
    episode_label TEXT,
    title TEXT NOT NULL,
    poster_url TEXT,
    media_type TEXT NOT NULL,
    position_secs REAL NOT NULL DEFAULT 0,
    duration_secs REAL NOT NULL DEFAULT 0,
    completed INTEGER NOT NULL DEFAULT 0,
    hidden INTEGER NOT NULL DEFAULT 0,
    updated_at INTEGER NOT NULL,
    next_json TEXT,
    UNIQUE (profile_id, source_id, item_id, episode_id)
);
CREATE INDEX IF NOT EXISTS watch_progress_recent ON watch_progress(profile_id, updated_at DESC);
CREATE TABLE IF NOT EXISTS my_list (
    profile_id INTEGER NOT NULL REFERENCES profiles(id) ON DELETE CASCADE,
    source_id TEXT NOT NULL,
    item_id TEXT NOT NULL,
    title TEXT NOT NULL,
    poster_url TEXT,
    media_type TEXT NOT NULL,
    year INTEGER,
    added_at INTEGER NOT NULL,
    PRIMARY KEY (profile_id, source_id, item_id)
);
";

#[derive(Debug, Clone, Serialize)]
pub struct ConnectionRow {
    pub id: i64,
    pub name: String,
    pub kind: String,
    pub base_url: String,
    pub blueprint: Value,
    pub enabled: bool,
    pub priority: i64,
    pub last_status: Option<String>,
    pub last_checked_at: Option<i64>,
    pub created_at: i64,
    /// Whether the other Rustflixes in this network may see it.
    pub shared: bool,
}

impl ConnectionRow {
    fn read(r: &Row) -> rusqlite::Result<Self> {
        let blueprint: String = r.get("blueprint_json")?;
        Ok(Self {
            id: r.get("id")?,
            name: r.get("name")?,
            kind: r.get("kind")?,
            base_url: r.get("base_url")?,
            blueprint: serde_json::from_str(&blueprint).unwrap_or(Value::Null),
            enabled: r.get("enabled")?,
            priority: r.get("priority")?,
            last_status: r.get("last_status")?,
            last_checked_at: r.get("last_checked_at")?,
            created_at: r.get("created_at")?,
            shared: r.get("shared")?,
        })
    }

    pub fn source_id(&self) -> String {
        format!("conn-{}", self.id)
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Library {
    pub id: i64,
    pub name: String,
    pub folder_path: String,
    pub media_type: String,
    pub last_scanned_at: Option<i64>,
    pub item_count: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalItem {
    pub id: String,
    pub library_id: i64,
    pub path: String,
    /// Same for every episode of one series; unique for a movie.
    pub group_key: String,
    pub title: String,
    pub episode_title: Option<String>,
    pub season: Option<i32>,
    pub episode: Option<i32>,
    pub year: Option<i32>,
    pub size: i64,
    pub mtime: i64,
    pub poster_path: Option<String>,
    pub added_at: i64,
}

impl LocalItem {
    fn read(r: &Row) -> rusqlite::Result<Self> {
        Ok(Self {
            id: r.get("id")?,
            library_id: r.get("library_id")?,
            path: r.get("path")?,
            group_key: r.get("group_key")?,
            title: r.get("title")?,
            episode_title: r.get("episode_title")?,
            season: r.get("season")?,
            episode: r.get("episode")?,
            year: r.get("year")?,
            size: r.get("size")?,
            mtime: r.get("mtime")?,
            poster_path: r.get("poster_path")?,
            added_at: r.get("added_at")?,
        })
    }
}

/// The episode after the one a progress entry belongs to.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NextEpisode {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub poster_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Progress {
    pub source_id: String,
    pub item_id: String,
    #[serde(default)]
    pub episode_id: String,
    #[serde(default)]
    pub episode_label: Option<String>,
    pub title: String,
    #[serde(default)]
    pub poster_url: Option<String>,
    pub media_type: String,
    #[serde(default)]
    pub position_secs: f64,
    #[serde(default)]
    pub duration_secs: f64,
    #[serde(default)]
    pub completed: bool,
    #[serde(default)]
    pub updated_at: i64,
    /// What Continue Watching offers once this one is finished.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next: Option<NextEpisode>,
}

impl Progress {
    fn read(r: &Row) -> rusqlite::Result<Self> {
        Ok(Self {
            source_id: r.get("source_id")?,
            item_id: r.get("item_id")?,
            episode_id: r.get("episode_id")?,
            episode_label: r.get("episode_label")?,
            title: r.get("title")?,
            poster_url: r.get("poster_url")?,
            media_type: r.get("media_type")?,
            position_secs: r.get("position_secs")?,
            duration_secs: r.get("duration_secs")?,
            completed: r.get("completed")?,
            updated_at: r.get("updated_at")?,
            next: r.get::<_, Option<String>>("next_json")?.and_then(|j| serde_json::from_str(&j).ok()),
        })
    }

    /// The entry Continue Watching shows: this episode, or the next one when this one is finished.
    fn to_continue(mut self) -> Option<Self> {
        let next = self.next.take();
        if !self.completed {
            return Some(self);
        }
        let next = next?;
        Some(Self {
            episode_id: next.id,
            episode_label: Some(next.label),
            poster_url: next.poster_url.or(self.poster_url),
            position_secs: 0.0,
            duration_secs: 0.0,
            completed: false,
            ..self
        })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ListEntry {
    pub source_id: String,
    pub item_id: String,
    pub title: String,
    #[serde(default)]
    pub poster_url: Option<String>,
    pub media_type: String,
    #[serde(default)]
    pub year: Option<i32>,
    #[serde(default)]
    pub added_at: i64,
}

fn has(conn: &Sqlite, table: &str, column: &str) -> bool {
    conn.prepare(&format!("SELECT {column} FROM {table} LIMIT 1")).is_ok()
}

/// Databases of Rustflix 0.x know only one person.
fn before_profiles(conn: &Sqlite) -> bool {
    has(conn, "watch_progress", "id") && !has(conn, "watch_progress", "profile_id")
}

/// Everything watched and listed so far goes to the first profile.
fn add_profiles(conn: &Sqlite) -> rusqlite::Result<()> {
    let next = if has(conn, "watch_progress", "next_json") { "next_json" } else { "NULL" };
    conn.execute_batch(&format!(
        "BEGIN;
         DROP INDEX IF EXISTS watch_progress_recent;
         ALTER TABLE watch_progress RENAME TO old_progress;
         ALTER TABLE my_list RENAME TO old_list;
         {PERSONAL}
         INSERT INTO watch_progress (id, profile_id, source_id, item_id, episode_id, episode_label, title, poster_url, media_type,
                                     position_secs, duration_secs, completed, hidden, updated_at, next_json)
         SELECT id, (SELECT MIN(id) FROM profiles), source_id, item_id, episode_id, episode_label, title, poster_url, media_type,
                position_secs, duration_secs, completed, hidden, updated_at, {next} FROM old_progress;
         INSERT INTO my_list (profile_id, source_id, item_id, title, poster_url, media_type, year, added_at)
         SELECT (SELECT MIN(id) FROM profiles), source_id, item_id, title, poster_url, media_type, year, added_at FROM old_list;
         DROP TABLE old_progress;
         DROP TABLE old_list;
         COMMIT;"
    ))
}

pub struct Db {
    conn: Mutex<Sqlite>,
}

impl Db {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let conn = Sqlite::open(path)?;
        if before_profiles(&conn) {
            // The tables are about to be rebuilt. A copy of the old file stays beside the new one.
            let copy = path.with_file_name("rustflix-before-profiles.db");
            if !copy.exists() {
                conn.execute("VACUUM INTO ?1", [copy.to_string_lossy()])?;
            }
        }
        Self::init(conn)
    }

    pub fn open_in_memory() -> Result<Self> {
        Self::init(Sqlite::open_in_memory()?)
    }

    fn init(conn: Sqlite) -> Result<Self> {
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        // `journal_mode` answers with the resulting mode ("memory" for in-memory databases).
        conn.query_row("PRAGMA journal_mode=WAL", [], |_| Ok(()))?;
        conn.execute_batch("PRAGMA synchronous=NORMAL; PRAGMA foreign_keys=ON;")?;
        conn.execute_batch(SCHEMA)?;
        conn.execute_batch(crate::titles::SCHEMA)?;
        if !has(&conn, "connections", "shared") {
            conn.execute_batch("ALTER TABLE connections ADD COLUMN shared INTEGER NOT NULL DEFAULT 1")?;
        }
        if before_profiles(&conn) {
            add_profiles(&conn)?;
        }
        conn.execute_batch(PERSONAL)?;
        Ok(Self { conn: Mutex::new(conn) })
    }

    pub(crate) fn lock(&self) -> MutexGuard<'_, Sqlite> {
        self.conn.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    pub fn journal_mode(&self) -> String {
        self.lock().query_row("PRAGMA journal_mode", [], |r| r.get(0)).unwrap_or_default()
    }

    // ---- settings -------------------------------------------------------------------------

    pub fn setting<T: DeserializeOwned>(&self, key: &str) -> Option<T> {
        let raw: Option<String> = self
            .lock()
            .query_row("SELECT value_json FROM settings WHERE key = ?1", [key], |r| r.get(0))
            .optional()
            .ok()
            .flatten();
        raw.and_then(|v| serde_json::from_str(&v).ok())
    }

    pub fn set_setting<T: Serialize>(&self, key: &str, value: &T) -> Result<()> {
        let json = serde_json::to_string(value)?;
        self.lock().execute(
            "INSERT INTO settings (key, value_json) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value_json = excluded.value_json",
            params![key, json],
        )?;
        Ok(())
    }

    // ---- connections ----------------------------------------------------------------------

    pub fn connections(&self) -> Result<Vec<ConnectionRow>> {
        let db = self.lock();
        let mut st = db.prepare("SELECT * FROM connections ORDER BY priority DESC, id")?;
        let rows = st.query_map([], ConnectionRow::read)?.collect::<rusqlite::Result<_>>()?;
        Ok(rows)
    }

    pub fn connection(&self, id: i64) -> Result<ConnectionRow> {
        self.lock()
            .query_row("SELECT * FROM connections WHERE id = ?1", [id], ConnectionRow::read)
            .optional()?
            .ok_or_else(|| AppError::NotFound("This connection no longer exists".into()))
    }

    /// A new connection is visible to the other Rustflixes at home until its owner hides it. Databases made by version 1.1
    /// would say otherwise, so it is written out.
    pub fn insert_connection(&self, name: &str, kind: &str, base_url: &str, blueprint: &Value) -> Result<i64> {
        let db = self.lock();
        db.execute(
            "INSERT INTO connections (name, kind, base_url, blueprint_json, created_at, shared) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![name, kind, base_url, blueprint.to_string(), now(), !crate::nearby::personal(blueprint)],
        )?;
        Ok(db.last_insert_rowid())
    }

    pub fn update_connection(&self, c: &ConnectionRow) -> Result<()> {
        self.lock().execute(
            "UPDATE connections SET name = ?2, kind = ?3, base_url = ?4, blueprint_json = ?5, enabled = ?6, priority = ?7, shared = ?8
             WHERE id = ?1",
            params![c.id, c.name, c.kind, c.base_url, c.blueprint.to_string(), c.enabled, c.priority, c.shared],
        )?;
        Ok(())
    }

    pub fn set_connection_status(&self, id: i64, status: &str) -> Result<()> {
        self.lock().execute(
            "UPDATE connections SET last_status = ?2, last_checked_at = ?3 WHERE id = ?1",
            params![id, status, now()],
        )?;
        Ok(())
    }

    pub fn delete_connection(&self, id: i64) -> Result<()> {
        self.lock().execute("DELETE FROM connections WHERE id = ?1", [id])?;
        self.forget_titles(&format!("conn-{id}"))
    }

    // ---- local libraries ------------------------------------------------------------------

    pub fn libraries(&self) -> Result<Vec<Library>> {
        let db = self.lock();
        let mut st = db.prepare(
            "SELECT l.*, (SELECT COUNT(*) FROM local_items i WHERE i.library_id = l.id) AS item_count
             FROM local_libraries l ORDER BY l.id",
        )?;
        let rows = st
            .query_map([], |r| {
                Ok(Library {
                    id: r.get("id")?,
                    name: r.get("name")?,
                    folder_path: r.get("folder_path")?,
                    media_type: r.get("media_type")?,
                    last_scanned_at: r.get("last_scanned_at")?,
                    item_count: r.get("item_count")?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(rows)
    }

    pub fn library(&self, id: i64) -> Result<Library> {
        self.libraries()?
            .into_iter()
            .find(|l| l.id == id)
            .ok_or_else(|| AppError::NotFound("This folder is no longer in the library".into()))
    }

    pub fn insert_library(&self, name: &str, folder: &str, media_type: &str) -> Result<i64> {
        let db = self.lock();
        let exists: bool = db.query_row(
            "SELECT EXISTS(SELECT 1 FROM local_libraries WHERE folder_path = ?1)",
            [folder],
            |r| r.get(0),
        )?;
        if exists {
            return Err(AppError::BadRequest("This folder is already in the library".into()));
        }
        db.execute(
            "INSERT INTO local_libraries (name, folder_path, media_type) VALUES (?1, ?2, ?3)",
            params![name, folder, media_type],
        )?;
        Ok(db.last_insert_rowid())
    }

    pub fn delete_library(&self, id: i64) -> Result<()> {
        self.lock().execute("DELETE FROM local_libraries WHERE id = ?1", [id])?;
        self.forget_titles(&format!("local-{id}"))
    }

    /// Replaces the library's contents with a fresh scan, keeping `added_at` for files already known.
    pub fn replace_local_items(&self, library_id: i64, items: &[LocalItem]) -> Result<()> {
        let mut db = self.lock();
        let tx = db.transaction()?;
        {
            let mut known = std::collections::HashMap::new();
            {
                let mut st = tx.prepare("SELECT id, added_at FROM local_items WHERE library_id = ?1")?;
                let rows = st.query_map([library_id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))?;
                for row in rows {
                    let (id, added) = row?;
                    known.insert(id, added);
                }
            }
            tx.execute("DELETE FROM local_items WHERE library_id = ?1", [library_id])?;
            let mut st = tx.prepare(
                "INSERT OR REPLACE INTO local_items
                 (id, library_id, path, group_key, title, episode_title, season, episode, year, size, mtime, poster_path, added_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
            )?;
            for i in items {
                let added = known.get(&i.id).copied().unwrap_or(i.added_at);
                st.execute(params![
                    i.id, library_id, i.path, i.group_key, i.title, i.episode_title, i.season, i.episode, i.year,
                    i.size, i.mtime, i.poster_path, added
                ])?;
            }
            tx.execute("UPDATE local_libraries SET last_scanned_at = ?2 WHERE id = ?1", params![library_id, now()])?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn local_items(&self, library_id: i64) -> Result<Vec<LocalItem>> {
        let db = self.lock();
        let mut st = db.prepare(
            "SELECT * FROM local_items WHERE library_id = ?1
             ORDER BY title COLLATE NOCASE, season, episode, path",
        )?;
        let rows = st.query_map([library_id], LocalItem::read)?.collect::<rusqlite::Result<_>>()?;
        Ok(rows)
    }

    pub fn local_item(&self, id: &str) -> Result<LocalItem> {
        self.lock()
            .query_row("SELECT * FROM local_items WHERE id = ?1", [id], LocalItem::read)
            .optional()?
            .ok_or_else(|| AppError::NotFound("This video is no longer in the library".into()))
    }

    pub fn local_meta(&self, library_id: i64) -> Result<std::collections::HashMap<String, Value>> {
        let db = self.lock();
        let mut st = db.prepare("SELECT group_key, meta_json FROM local_meta WHERE library_id = ?1")?;
        let rows = st.query_map([library_id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        let mut out = std::collections::HashMap::new();
        for row in rows {
            let (k, v) = row?;
            out.insert(k, serde_json::from_str(&v).unwrap_or(Value::Null));
        }
        Ok(out)
    }

    pub fn set_local_meta(&self, library_id: i64, group_key: &str, meta: &Value) -> Result<()> {
        self.lock().execute(
            "INSERT OR REPLACE INTO local_meta (library_id, group_key, meta_json) VALUES (?1, ?2, ?3)",
            params![library_id, group_key, meta.to_string()],
        )?;
        Ok(())
    }

    // ---- watch progress -------------------------------------------------------------------

    pub fn save_progress(&self, profile: i64, p: &Progress) -> Result<()> {
        let next = p.next.as_ref().map(serde_json::to_string).transpose()?;
        self.lock().execute(
            "INSERT INTO watch_progress
             (source_id, item_id, episode_id, episode_label, title, poster_url, media_type,
              position_secs, duration_secs, completed, hidden, updated_at, next_json, profile_id)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, 0, ?11, ?12, ?13)
             ON CONFLICT(profile_id, source_id, item_id, episode_id) DO UPDATE SET
               episode_label = COALESCE(excluded.episode_label, episode_label),
               title = excluded.title,
               poster_url = COALESCE(excluded.poster_url, poster_url),
               media_type = excluded.media_type,
               position_secs = excluded.position_secs,
               duration_secs = CASE WHEN excluded.duration_secs > 0 THEN excluded.duration_secs ELSE duration_secs END,
               completed = excluded.completed,
               hidden = 0,
               updated_at = excluded.updated_at,
               next_json = excluded.next_json",
            params![
                p.source_id, p.item_id, p.episode_id, p.episode_label, p.title, p.poster_url, p.media_type,
                p.position_secs, p.duration_secs, p.completed, now(), next, profile
            ],
        )?;
        Ok(())
    }

    /// The latest episode of each title, or the one after it when that was finished. Titles removed from the shelf and
    /// titles without another episode are left out.
    pub fn continue_watching(&self, profile: i64, limit: usize) -> Result<Vec<Progress>> {
        Ok(self.latest(profile, 500)?.into_iter().filter_map(Progress::to_continue).take(limit).collect())
    }

    /// Finished episodes of which nobody has noted yet what comes next.
    pub fn next_unknown(&self, profile: i64, limit: usize) -> Result<Vec<Progress>> {
        let open = |p: &Progress| p.completed && p.next.is_none() && !p.episode_id.is_empty();
        Ok(self.latest(profile, 500)?.into_iter().filter(open).take(limit).collect())
    }

    /// The same for everybody who has watched it.
    pub fn set_next(&self, p: &Progress, next: &NextEpisode) -> Result<()> {
        self.lock().execute(
            "UPDATE watch_progress SET next_json = ?4 WHERE source_id = ?1 AND item_id = ?2 AND episode_id = ?3",
            params![p.source_id, p.item_id, p.episode_id, serde_json::to_string(next)?],
        )?;
        Ok(())
    }

    /// What was watched last of each title, newest first.
    fn latest(&self, profile: i64, limit: u32) -> Result<Vec<Progress>> {
        let db = self.lock();
        let mut st = db.prepare(
            "SELECT * FROM watch_progress w
             WHERE w.profile_id = ?2 AND w.hidden = 0
               AND NOT EXISTS (
                 SELECT 1 FROM watch_progress n
                 WHERE n.profile_id = w.profile_id AND n.source_id = w.source_id AND n.item_id = w.item_id
                   AND (n.updated_at > w.updated_at OR (n.updated_at = w.updated_at AND n.id > w.id)))
             ORDER BY w.updated_at DESC, w.id DESC LIMIT ?1",
        )?;
        let rows = st.query_map(params![limit, profile], Progress::read)?.collect::<rusqlite::Result<_>>()?;
        Ok(rows)
    }

    /// Everything this person has watched, for the suggestions. Titles taken off the shelf count as well.
    pub fn history(&self, profile: i64) -> Result<Vec<Progress>> {
        let db = self.lock();
        let mut st = db.prepare("SELECT * FROM watch_progress WHERE profile_id = ?1 ORDER BY updated_at DESC LIMIT 2000")?;
        let rows = st.query_map([profile], Progress::read)?.collect::<rusqlite::Result<_>>()?;
        Ok(rows)
    }

    pub fn item_progress(&self, profile: i64, source_id: &str, item_id: &str) -> Result<Vec<Progress>> {
        let db = self.lock();
        let mut st = db.prepare(
            "SELECT * FROM watch_progress WHERE source_id = ?1 AND item_id = ?2 AND profile_id = ?3 ORDER BY updated_at DESC, id DESC",
        )?;
        let rows = st.query_map(params![source_id, item_id, profile], Progress::read)?.collect::<rusqlite::Result<_>>()?;
        Ok(rows)
    }

    /// Hides a title from Continue Watching without losing its watched checkmarks.
    pub fn hide_progress(&self, profile: i64, source_id: &str, item_id: &str) -> Result<()> {
        self.lock().execute(
            "UPDATE watch_progress SET hidden = 1 WHERE source_id = ?1 AND item_id = ?2 AND profile_id = ?3",
            params![source_id, item_id, profile],
        )?;
        Ok(())
    }

    // ---- my list --------------------------------------------------------------------------

    pub fn my_list(&self, profile: i64) -> Result<Vec<ListEntry>> {
        let db = self.lock();
        let mut st = db.prepare("SELECT * FROM my_list WHERE profile_id = ?1 ORDER BY added_at DESC, rowid DESC")?;
        let rows = st
            .query_map([profile], |r| {
                Ok(ListEntry {
                    source_id: r.get("source_id")?,
                    item_id: r.get("item_id")?,
                    title: r.get("title")?,
                    poster_url: r.get("poster_url")?,
                    media_type: r.get("media_type")?,
                    year: r.get("year")?,
                    added_at: r.get("added_at")?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(rows)
    }

    pub fn in_my_list(&self, profile: i64, source_id: &str, item_id: &str) -> bool {
        self.lock()
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM my_list WHERE source_id = ?1 AND item_id = ?2 AND profile_id = ?3)",
                params![source_id, item_id, profile],
                |r| r.get(0),
            )
            .unwrap_or(false)
    }

    pub fn add_to_list(&self, profile: i64, e: &ListEntry) -> Result<()> {
        self.lock().execute(
            "INSERT OR REPLACE INTO my_list (source_id, item_id, title, poster_url, media_type, year, added_at, profile_id)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![e.source_id, e.item_id, e.title, e.poster_url, e.media_type, e.year, now(), profile],
        )?;
        Ok(())
    }

    pub fn remove_from_list(&self, profile: i64, source_id: &str, item_id: &str) -> Result<()> {
        self.lock().execute("DELETE FROM my_list WHERE source_id = ?1 AND item_id = ?2 AND profile_id = ?3", params![source_id, item_id, profile])?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profiles::Profile;
    use serde_json::json;

    fn progress(ep: &str, pos: f64) -> Progress {
        Progress {
            source_id: "conn-1".into(),
            item_id: "show".into(),
            episode_id: ep.into(),
            episode_label: Some(format!("Episode {ep}")),
            title: "Show".into(),
            poster_url: None,
            media_type: "tv".into(),
            position_secs: pos,
            duration_secs: 100.0,
            completed: false,
            updated_at: 0,
            next: None,
        }
    }

    #[test]
    fn a_finished_episode_makes_room_for_the_next_one() {
        let db = Db::open_in_memory().unwrap();
        let next = NextEpisode { id: "9".into(), label: "Episode 9".into(), poster_url: None };
        let mut p = Progress { poster_url: Some("/p".into()), next: Some(next.clone()), ..progress("8", 40.0) };
        db.save_progress(1, &p).unwrap();
        let shown = db.continue_watching(1, 10).unwrap();
        assert_eq!((shown[0].episode_id.as_str(), shown[0].position_secs, shown[0].next.is_none()), ("8", 40.0, true));

        (p.position_secs, p.completed) = (94.0, true);
        db.save_progress(1, &p).unwrap();
        let shown = db.continue_watching(1, 10).unwrap();
        assert_eq!((shown.len(), shown[0].episode_id.as_str(), shown[0].episode_label.as_deref()), (1, "9", Some("Episode 9")));
        assert_eq!((shown[0].position_secs, shown[0].completed, shown[0].poster_url.as_deref()), (0.0, false, Some("/p")));

        // Finished before anyone noted what comes next: looked up later.
        p.next = None;
        db.save_progress(1, &p).unwrap();
        assert!(db.continue_watching(1, 10).unwrap().is_empty());
        let open = db.next_unknown(1, 5).unwrap();
        assert_eq!(open[0].episode_id, "8");
        db.set_next(&open[0], &next).unwrap();
        assert!(db.next_unknown(1, 5).unwrap().is_empty());
        assert_eq!(db.continue_watching(1, 10).unwrap()[0].episode_id, "9");
        db.hide_progress(1, "conn-1", "show").unwrap();
        assert!(db.continue_watching(1, 10).unwrap().is_empty());
    }

    /// The tables as version 0.1 made them.
    const OLD: &str = "
        CREATE TABLE watch_progress (id INTEGER PRIMARY KEY AUTOINCREMENT, source_id TEXT NOT NULL, item_id TEXT NOT NULL,
            episode_id TEXT NOT NULL DEFAULT '', episode_label TEXT, title TEXT NOT NULL, poster_url TEXT, media_type TEXT NOT NULL,
            position_secs REAL NOT NULL DEFAULT 0, duration_secs REAL NOT NULL DEFAULT 0, completed INTEGER NOT NULL DEFAULT 0,
            hidden INTEGER NOT NULL DEFAULT 0, updated_at INTEGER NOT NULL, UNIQUE (source_id, item_id, episode_id));
        CREATE INDEX watch_progress_recent ON watch_progress(updated_at DESC);
        CREATE TABLE my_list (source_id TEXT NOT NULL, item_id TEXT NOT NULL, title TEXT NOT NULL, poster_url TEXT, media_type TEXT NOT NULL,
            year INTEGER, added_at INTEGER NOT NULL, PRIMARY KEY (source_id, item_id));
        INSERT INTO watch_progress (source_id, item_id, episode_id, title, media_type, position_secs, updated_at) VALUES ('a', 'b', '3', 'T', 'tv', 70, 5);
        INSERT INTO my_list VALUES ('a', 'c', 'Later', NULL, 'movie', 2001, 7);";

    #[test]
    fn databases_of_older_versions_keep_everything() {
        for newer in [false, true] {
            let dir = std::env::temp_dir().join(format!("rustflix-old-{}-{newer}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            let old = Sqlite::open(dir.join("rustflix.db")).unwrap();
            old.execute_batch(OLD).unwrap();
            if newer {
                old.execute_batch(r#"ALTER TABLE watch_progress ADD COLUMN next_json TEXT; UPDATE watch_progress SET completed = 1, next_json = '{"id": "4", "label": "Episode 4"}'"#).unwrap();
            }
            drop(old);
            // Opening it twice must not change anything again.
            for _ in 0..2 {
                let db = Db::open(&dir.join("rustflix.db")).unwrap();
                let first = db.profiles().unwrap()[0].id;
                let shown = db.continue_watching(first, 10).unwrap();
                assert_eq!((shown.len(), shown[0].title.as_str(), shown[0].episode_id.as_str()), (1, "T", if newer { "4" } else { "3" }));
                assert_eq!(db.my_list(first).unwrap()[0].year, Some(2001));
            }
            assert!(before_profiles(&Sqlite::open(dir.join("rustflix-before-profiles.db")).unwrap()), "the copy is the old file");
            std::fs::remove_dir_all(&dir).unwrap();
        }
    }

    #[test]
    fn every_profile_has_its_own_shelf() {
        let db = Db::open_in_memory().unwrap();
        let kid = db.add_profile("Mia", "cat").unwrap();
        db.save_progress(1, &progress("1", 5.0)).unwrap();
        db.save_progress(kid.id, &progress("2", 9.0)).unwrap();
        assert_eq!(db.continue_watching(1, 9).unwrap()[0].episode_id, "1");
        assert_eq!(db.continue_watching(kid.id, 9).unwrap()[0].episode_id, "2");
        db.hide_progress(kid.id, "conn-1", "show").unwrap();
        assert_eq!(db.continue_watching(1, 9).unwrap().len(), 1);
        db.change_profile(kid.id, "Mia B.", "owl").unwrap();
        assert_eq!(db.profiles().unwrap()[1], Profile { id: kid.id, name: "Mia B.".into(), avatar: "owl".into() });
        db.delete_profile(kid.id).unwrap();
        assert!(db.history(kid.id).unwrap().is_empty(), "what she watched goes with her");
        assert!(db.delete_profile(1).is_err(), "one profile always stays");
        assert!(db.add_profile("  ", "cat").is_err());
    }

    #[test]
    fn file_database_uses_wal() {
        let dir = std::env::temp_dir().join(format!("rustflix-db-{}", std::process::id()));
        let db = Db::open(&dir.join("t.db")).unwrap();
        assert_eq!(db.journal_mode(), "wal");
        drop(db);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn continue_watching_shows_only_the_latest_unfinished_episode() {
        let db = Db::open_in_memory().unwrap();
        db.save_progress(1, &progress("1", 50.0)).unwrap();
        db.save_progress(1, &progress("2", 10.0)).unwrap();
        let cw = db.continue_watching(1, 10).unwrap();
        assert_eq!(cw.len(), 1);
        assert_eq!(cw[0].episode_id, "2");

        // Finishing the latest episode must not bring episode 1 back.
        let mut done = progress("2", 99.0);
        done.completed = true;
        db.save_progress(1, &done).unwrap();
        assert!(db.continue_watching(1, 10).unwrap().is_empty());
        assert_eq!(db.item_progress(1, "conn-1", "show").unwrap().len(), 2);
    }

    #[test]
    fn hidden_titles_come_back_when_watched_again() {
        let db = Db::open_in_memory().unwrap();
        db.save_progress(1, &progress("1", 5.0)).unwrap();
        db.hide_progress(1, "conn-1", "show").unwrap();
        assert!(db.continue_watching(1, 10).unwrap().is_empty());
        db.save_progress(1, &progress("1", 20.0)).unwrap();
        let cw = db.continue_watching(1, 10).unwrap();
        assert_eq!((cw.len(), cw[0].position_secs), (1, 20.0));
    }

    #[test]
    fn settings_connections_and_list() {
        let db = Db::open_in_memory().unwrap();
        db.set_setting("risk_accepted", &123_i64).unwrap();
        assert_eq!(db.setting::<i64>("risk_accepted"), Some(123));
        let id = db.insert_connection("A", "m3u", "https://a.test", &json!({"x": 1})).unwrap();
        let mut c = db.connection(id).unwrap();
        assert!(c.enabled);
        c.enabled = false;
        db.update_connection(&c).unwrap();
        assert!(!db.connection(id).unwrap().enabled);
        db.delete_connection(id).unwrap();
        assert!(matches!(db.connection(id), Err(AppError::NotFound(_))));

        let e = ListEntry {
            source_id: "conn-1".into(),
            item_id: "a".into(),
            title: "A".into(),
            poster_url: None,
            media_type: "movie".into(),
            year: Some(2001),
            added_at: 0,
        };
        db.add_to_list(1, &e).unwrap();
        db.add_to_list(1, &e).unwrap();
        assert_eq!(db.my_list(1).unwrap().len(), 1);
        assert!(db.in_my_list(1, "conn-1", "a"));
        db.remove_from_list(1, "conn-1", "a").unwrap();
        assert!(!db.in_my_list(1, "conn-1", "a"));
    }

    #[test]
    fn deleting_a_library_deletes_its_items() {
        let db = Db::open_in_memory().unwrap();
        let lib = db.insert_library("Movies", "/m", "movie").unwrap();
        assert!(db.insert_library("Again", "/m", "movie").is_err());
        let item = LocalItem {
            id: "x".into(),
            library_id: lib,
            path: "/m/a.mkv".into(),
            group_key: "x".into(),
            title: "A".into(),
            episode_title: None,
            season: None,
            episode: None,
            year: None,
            size: 1,
            mtime: 1,
            poster_path: None,
            added_at: 7,
        };
        db.replace_local_items(lib, std::slice::from_ref(&item)).unwrap();
        db.replace_local_items(lib, &[LocalItem { added_at: 99, ..item }]).unwrap();
        assert_eq!(db.local_items(lib).unwrap()[0].added_at, 7);
        db.delete_library(lib).unwrap();
        assert!(db.local_item("x").is_err());
    }
}
