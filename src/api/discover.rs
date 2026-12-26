//! The filters: titles from the memory of Rustflix that fit every wish.

use crate::{
    error::{AppError, Result},
    learn::{self, Outlook},
    profiles::Viewer,
    providers::{self, MediaType},
    state::App,
    titles::{Choices, Filter, Found},
};
use axum::{
    Json,
    extract::{Query, State},
};
use serde::{Deserialize, Serialize};

/// The database works on its own thread, because looking through thousands of titles takes a moment.
async fn ask<T: Send + 'static>(app: &App, question: impl FnOnce(&App, &[String]) -> Result<T> + Send + 'static) -> Result<T> {
    let app = app.clone();
    let work = move || {
        let ids: Vec<String> = providers::sources(&app)?.into_iter().map(|s| s.id).collect();
        question(&app, &ids)
    };
    tokio::task::spawn_blocking(work).await.map_err(|e| AppError::Internal(e.to_string()))?
}

#[derive(Serialize)]
pub struct Answer {
    #[serde(flatten)]
    found: Found,
    #[serde(flatten)]
    outlook: Outlook,
}

pub async fn titles(State(app): State<App>, Viewer(profile): Viewer, Query(f): Query<Filter>) -> Result<Json<Answer>> {
    app.touch();
    let answer = ask(&app, move |app, ids| Ok(Answer { found: app.db.find_titles(&f, ids, profile)?, outlook: learn::want(app, &f)? })).await?;
    Ok(Json(answer))
}

#[derive(Deserialize)]
pub struct Kind {
    r#type: Option<MediaType>,
}

pub async fn choices(State(app): State<App>, Query(k): Query<Kind>) -> Result<Json<Choices>> {
    Ok(Json(ask(&app, move |app, ids| app.db.title_choices(k.r#type, ids)).await?))
}
