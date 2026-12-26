//! The people of the house. Everybody has their own Continue Watching, My List and suggestions.
//!
//! There is no password, as everywhere in Rustflix: whoever is in the home network can choose any profile.

use crate::{
    db::{Db, now},
    error::{AppError, Result},
    state::App,
};
use axum::{
    extract::FromRequestParts,
    http::{header, request::Parts},
};
use serde::{Deserialize, Serialize};
use std::convert::Infallible;

const MOST: usize = 12;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Profile {
    pub id: i64,
    pub name: String,
    /// Name of one of the pictures in web/src/js/12-profiles.js.
    pub avatar: String,
}

fn tidy(name: &str) -> Result<String> {
    let name: String = name.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(24).collect();
    if name.is_empty() { Err(AppError::BadRequest("Give the profile a name".into())) } else { Ok(name) }
}

fn picture(avatar: &str) -> String {
    avatar.chars().filter(char::is_ascii_alphanumeric).take(20).collect()
}

impl Db {
    pub fn profiles(&self) -> Result<Vec<Profile>> {
        let db = self.lock();
        let mut st = db.prepare("SELECT id, name, avatar FROM profiles ORDER BY id")?;
        let rows = st.query_map([], |r| Ok(Profile { id: r.get(0)?, name: r.get(1)?, avatar: r.get(2)? }))?.collect::<rusqlite::Result<_>>()?;
        Ok(rows)
    }

    pub fn add_profile(&self, name: &str, avatar: &str) -> Result<Profile> {
        let name = tidy(name)?;
        if self.profiles()?.len() >= MOST {
            return Err(AppError::BadRequest(format!("{MOST} profiles are the most there can be")));
        }
        let db = self.lock();
        let avatar = picture(avatar);
        db.execute("INSERT INTO profiles (name, avatar, created_at) VALUES (?1, ?2, ?3)", rusqlite::params![name, avatar, now()])?;
        Ok(Profile { id: db.last_insert_rowid(), name, avatar })
    }

    pub fn change_profile(&self, id: i64, name: &str, avatar: &str) -> Result<Profile> {
        let (name, avatar) = (tidy(name)?, picture(avatar));
        let changed = self.lock().execute("UPDATE profiles SET name = ?2, avatar = ?3 WHERE id = ?1", rusqlite::params![id, name, avatar])?;
        if changed == 0 {
            return Err(AppError::NotFound("This profile no longer exists".into()));
        }
        Ok(Profile { id, name, avatar })
    }

    /// Deletes a profile with everything it has watched and listed.
    pub fn delete_profile(&self, id: i64) -> Result<()> {
        if self.profiles()?.iter().all(|p| p.id == id) {
            return Err(AppError::BadRequest("One profile has to stay".into()));
        }
        self.lock().execute("DELETE FROM profiles WHERE id = ?1", [id])?;
        Ok(())
    }
}

pub const COOKIE: &str = "rf-profile";

/// Who is watching: the profile chosen in this browser, or else the first one.
#[derive(Debug, Clone, Copy)]
pub struct Viewer(pub i64);

impl FromRequestParts<App> for Viewer {
    type Rejection = Infallible;

    async fn from_request_parts(parts: &mut Parts, app: &App) -> std::result::Result<Self, Infallible> {
        let cookies = parts.headers.get_all(header::COOKIE).iter().filter_map(|h| h.to_str().ok()).flat_map(|h| h.split(';'));
        let chosen = cookies.filter_map(|c| c.trim().split_once('=')).find(|(k, _)| *k == COOKIE).and_then(|(_, v)| v.parse().ok());
        let all = app.db.profiles().unwrap_or_default();
        let first = all.first().map_or(1, |p| p.id);
        Ok(Self(chosen.filter(|id| all.iter().any(|p| p.id == *id)).unwrap_or(first)))
    }
}
