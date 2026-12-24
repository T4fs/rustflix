//! Optional artwork and descriptions for local files. Only runs when the user entered a TMDB key.

use crate::{error::Result, net::read_limited, state::App};
use serde_json::{Value, json};
use std::collections::HashMap;
use url::Url;

const API: &str = "https://api.themoviedb.org/3";
const IMAGES: &str = "https://image.tmdb.org/t/p";

/// Best match: the right year if known, otherwise TMDB's first (most popular) result.
fn pick(results: &Value, year: Option<i32>) -> Option<&Value> {
    let list = results["results"].as_array()?;
    let same_year = |r: &&Value| {
        let date = r["release_date"].as_str().or(r["first_air_date"].as_str()).unwrap_or_default();
        year.is_some_and(|y| date.starts_with(&y.to_string()))
    };
    list.iter().find(same_year).or(list.first())
}

fn to_meta(d: &Value) -> Value {
    let image = |k: &str, size: &str| d[k].as_str().map(|p| format!("{IMAGES}/{size}{p}"));
    let names = |v: &Value| -> Vec<String> {
        v.as_array().into_iter().flatten().filter_map(|g| g["name"].as_str()).take(10).map(str::to_string).collect()
    };
    let date = d["release_date"].as_str().or(d["first_air_date"].as_str()).unwrap_or_default();
    json!({
        "title": d["title"].as_str().or(d["name"].as_str()),
        "poster": image("poster_path", "w500"),
        "backdrop": image("backdrop_path", "w1280"),
        "synopsis": d["overview"].as_str().filter(|s| !s.is_empty()),
        "rating": d["vote_average"].as_f64().filter(|r| *r > 0.0).map(|r| format!("{r:.1}")),
        "year": date.get(..4).and_then(|y| y.parse::<i32>().ok()),
        "genres": names(&d["genres"]),
        "cast": names(&d["credits"]["cast"]),
    })
}

async fn get(app: &App, key: &str, path: &str, query: &[(&str, &str)]) -> Result<Value> {
    let mut url = Url::parse(&format!("{API}{path}")).expect("valid address");
    url.query_pairs_mut().extend_pairs(query);
    // v4 tokens are JWTs and go in a header; v3 keys go in the query.
    let bearer = key.starts_with("ey");
    if !bearer {
        url.query_pairs_mut().append_pair("api_key", key);
    }
    let mut req = app.http.client("tmdb", false)?.get(url);
    if bearer {
        req = req.bearer_auth(key);
    }
    let bytes = read_limited(req.send().await?.error_for_status()?, 4 << 20).await?;
    Ok(serde_json::from_slice(&bytes)?)
}

/// Looks up every title of a library that has no metadata yet.
pub async fn enrich(app: &App, library_id: i64) -> Result<()> {
    let Some(key) = app.db.setting::<String>("tmdb_api_key").filter(|k| !k.is_empty()) else { return Ok(()) };
    let known = app.db.local_meta(library_id)?;
    let mut wanted: HashMap<String, (String, Option<i32>, bool)> = HashMap::new();
    for i in app.db.local_items(library_id)? {
        if !known.contains_key(&i.group_key) {
            wanted.entry(i.group_key).or_insert((i.title, i.year, i.episode.is_some()));
        }
    }
    for (group, (title, year, series)) in wanted {
        let kind = if series { "tv" } else { "movie" };
        let results = get(app, &key, &format!("/search/{kind}"), &[("query", &title)]).await?;
        let meta = match pick(&results, year).and_then(|r| r["id"].as_i64()) {
            Some(id) => to_meta(&get(app, &key, &format!("/{kind}/{id}"), &[("append_to_response", "credits")]).await?),
            // Remember the miss, so the next scan does not ask again.
            None => json!({}),
        };
        app.db.set_local_meta(library_id, &group, &meta)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefers_the_right_year() {
        let r = json!({"results": [{"id": 1, "release_date": "1990-01-01"}, {"id": 2, "release_date": "2010-05-05"}]});
        assert_eq!(pick(&r, Some(2010)).unwrap()["id"], 2);
        assert_eq!(pick(&r, None).unwrap()["id"], 1);
        assert!(pick(&json!({"results": []}), None).is_none());
        let m = to_meta(&json!({"name": "X", "first_air_date": "2001-02-03", "poster_path": "/p.jpg", "vote_average": 7.25, "genres": [{"name": "Drama"}]}));
        assert_eq!((m["title"].as_str(), m["year"].as_i64(), m["genres"][0].as_str()), (Some("X"), Some(2001), Some("Drama")));
        assert_eq!(m["poster"], "https://image.tmdb.org/t/p/w500/p.jpg");
    }
}
