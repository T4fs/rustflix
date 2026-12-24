//! Turns a downloaded page into something rules can read: its HTML, or the data a framework embedded in it.

use crate::error::{AppError, Result};
use regex::Regex;
use scraper::{Html, Selector};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::{collections::HashMap, sync::LazyLock};
use url::Url;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DocKind {
    #[default]
    Html,
    Json,
    /// Next.js `__NEXT_DATA__`.
    NextData,
    /// Nuxt `__NUXT_DATA__` or `window.__NUXT__`.
    Nuxt,
    /// SvelteKit `__data.json`.
    Sveltekit,
    /// schema.org JSON-LD blocks.
    Jsonld,
    Rss,
    /// The page after its scripts ran, read through the headless browser. Slow; for lists built in JavaScript.
    Rendered,
}

pub enum Document {
    Html(Html),
    Json(Value),
}

pub fn selector(s: &'static str) -> Selector {
    Selector::parse(s).expect("valid selector")
}

fn script(html: &Html, id: &str) -> Option<String> {
    let sel = Selector::parse(&format!("script#{id}")).ok()?;
    Some(html.select(&sel).next()?.text().collect())
}

/// Undoes devalue's flattening, which SvelteKit and Nuxt use: numbers inside containers are positions in `flat`.
pub fn unflatten(flat: &[Value]) -> Value {
    unflatten_with_chunks(flat, &HashMap::new())
}

fn unflatten_with_chunks(flat: &[Value], chunks: &HashMap<i64, Value>) -> Value {
    fn at(flat: &[Value], chunks: &HashMap<i64, Value>, i: i64, depth: usize) -> Value {
        // Negative positions stand for undefined, NaN and the like. The depth limit stops cyclic data.
        let Some(v) = usize::try_from(i).ok().and_then(|i| flat.get(i)).filter(|_| depth < 40) else { return Value::Null };
        let child = |v: &Value| v.as_i64().map_or(Value::Null, |i| at(flat, chunks, i, depth + 1));
        match v {
            Value::Object(o) => Value::Object(o.iter().map(|(k, v)| (k.clone(), child(v))).collect::<Map<_, _>>()),
            Value::Array(a) => match (a.first().and_then(Value::as_str), a.len()) {
                // Tagged values: ["Date", "..."], ["Reactive", 3], ["Set", 1, 2], ["Promise", chunkIdIdx], ...
                (Some("Date" | "BigInt" | "URL" | "RegExp"), _) => a.get(1).cloned().unwrap_or_default(),
                (Some("Set"), _) => Value::Array(a[1..].iter().map(child).collect()),
                (Some("Promise"), 2) => child(&a[1]).as_i64().and_then(|id| chunks.get(&id).cloned()).unwrap_or(Value::Null),
                (Some(_), 2) => child(&a[1]),
                (Some(_), _) => Value::Null,
                _ => Value::Array(a.iter().map(child).collect()),
            },
            other => other.clone(),
        }
    }
    // Positions multiply shared objects, so refuse absurdly large inputs.
    if flat.len() > 200_000 { Value::Null } else { at(flat, chunks, 0, 0) }
}

/// Address of the data endpoint SvelteKit serves next to every page.
pub fn sveltekit_url(page: &Url) -> Url {
    let mut url = page.clone();
    let path = page.path().trim_end_matches('/');
    url.set_path(&format!("{path}/__data.json"));
    url
}

fn sveltekit(text: &str) -> Option<Value> {
    let mut lines = text.lines().filter(|l| !l.trim().is_empty());
    let root: Value = serde_json::from_str(lines.next()?).ok()?;
    let mut chunks = HashMap::new();
    for line in lines {
        if let Ok(chunk) = serde_json::from_str::<Value>(line)
            && chunk["type"] == "chunk"
            && let Some(id) = chunk["id"].as_i64()
            && let Some(data) = chunk["data"].as_array()
        {
            chunks.insert(id, unflatten_with_chunks(data, &chunks));
        }
    }
    let nodes: Vec<Value> = root["nodes"]
        .as_array()?
        .iter()
        .filter_map(|n| n["data"].as_array())
        .map(|d| unflatten_with_chunks(d, &chunks))
        .collect();
    (!nodes.is_empty()).then(|| json!({ "nodes": nodes }))
}

fn nuxt(html: &Html, text: &str) -> Option<Value> {
    if let Some(raw) = script(html, "__NUXT_DATA__") {
        let flat: Vec<Value> = serde_json::from_str(&raw).ok()?;
        return Some(unflatten(&flat));
    }
    let after = &text[text.find("window.__NUXT__=")? + "window.__NUXT__=".len()..];
    // Only plain JSON; the function form would need a JavaScript engine.
    serde_json::Deserializer::from_str(after).into_iter::<Value>().next()?.ok()
}

fn json_ld(html: &Html) -> Vec<Value> {
    static BLOCKS: LazyLock<Selector> = LazyLock::new(|| selector(r#"script[type="application/ld+json"]"#));
    let mut out = Vec::new();
    for s in html.select(&BLOCKS) {
        let Ok(v) = serde_json::from_str::<Value>(&s.text().collect::<String>()) else { continue };
        let entries = match v {
            Value::Array(a) => a,
            other => vec![other],
        };
        for mut e in entries {
            match e.get_mut("@graph").map(Value::take) {
                Some(Value::Array(graph)) => out.extend(graph),
                _ => out.push(e),
            }
        }
    }
    out
}

fn unescape_xml(s: &str) -> String {
    let s = s.trim();
    let s = s.strip_prefix("<![CDATA[").and_then(|s| s.strip_suffix("]]>")).unwrap_or(s);
    s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&#39;", "'").replace("&amp;", "&").trim().to_string()
}

/// RSS and Atom entries as `{"items": [{title, link, description, image, enclosure}]}`.
fn rss(text: &str) -> Option<Value> {
    static ITEM: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?s)<(?:item|entry)[\s>](.*?)</(?:item|entry)>").expect("valid pattern"));
    static IMG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"<img[^>]+src=["']([^"']+)"#).expect("valid pattern"));
    if !text.contains("<rss") && !text.contains("<feed") {
        return None;
    }
    let tag = |body: &str, name: &str| {
        let re = super::rules::regex(&format!(r"(?s)<{name}(?:\s[^>]*)?>(.*?)</{name}>"))?;
        re.captures(body).map(|c| unescape_xml(&c[1])).filter(|s| !s.is_empty())
    };
    let attr = |body: &str, name: &str, attr: &str| {
        let re = super::rules::regex(&format!(r#"<{name}\s[^>]*\b{attr}=["']([^"']+)"#))?;
        re.captures(body).map(|c| unescape_xml(&c[1]))
    };
    let items: Vec<Value> = ITEM
        .captures_iter(text)
        .map(|c| {
            let body = &c[1];
            let description = tag(body, "description").or_else(|| tag(body, "summary"));
            let image = attr(body, "media:thumbnail", "url")
                .or_else(|| attr(body, "media:content", "url"))
                .or_else(|| attr(body, "itunes:image", "href"))
                .or_else(|| IMG.captures(description.as_deref().unwrap_or_default()).map(|c| c[1].to_string()));
            json!({
                "title": tag(body, "title"),
                "link": tag(body, "link").or_else(|| attr(body, "link", "href")),
                "description": description.map(|d| super::rules::squeeze(&Html::parse_fragment(&d).root_element().text().collect::<String>())),
                "image": image,
                "enclosure": attr(body, "enclosure", "url"),
            })
        })
        .collect();
    (!items.is_empty()).then(|| json!({ "items": items }))
}

impl Document {
    pub fn read(kind: DocKind, text: &str) -> Result<Self> {
        let none = |what: &str| AppError::Upstream(format!("The page contains no {what}"));
        let html = || Html::parse_document(text);
        Ok(match kind {
            DocKind::Html | DocKind::Rendered => Self::Html(html()),
            DocKind::Json => Self::Json(
                serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|_| none("valid JSON"))?,
            ),
            DocKind::NextData => {
                let raw = script(&html(), "__NEXT_DATA__").ok_or_else(|| none("Next.js data"))?;
                Self::Json(serde_json::from_str(&raw).map_err(|_| none("readable Next.js data"))?)
            }
            DocKind::Nuxt => Self::Json(nuxt(&html(), text).ok_or_else(|| none("Nuxt data"))?),
            DocKind::Sveltekit => Self::Json(sveltekit(text).ok_or_else(|| none("SvelteKit data"))?),
            DocKind::Jsonld => Self::Json(Value::Array(json_ld(&html()))),
            DocKind::Rss => Self::Json(rss(text).ok_or_else(|| none("RSS entries"))?),
        })
    }

    pub fn root(&self) -> super::rules::Node<'_> {
        match self {
            Self::Html(h) => super::rules::Node::Html(h.root_element()),
            Self::Json(v) => super::rules::Node::Json(v),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn json_of(kind: DocKind, text: &str) -> Value {
        match Document::read(kind, text).unwrap() {
            Document::Json(v) => v,
            Document::Html(_) => panic!("expected JSON"),
        }
    }

    #[test]
    fn next_data() {
        let v = json_of(DocKind::NextData, r#"<html><script id="__NEXT_DATA__" type="application/json">{"props":{"a":1}}</script></html>"#);
        assert_eq!(v, json!({"props": {"a": 1}}));
        assert!(Document::read(DocKind::NextData, "<html></html>").is_err());
    }

    #[test]
    fn sveltekit_data() {
        let text = r#"{"type":"data","nodes":[{"type":"skip"},{"type":"data","data":[{"movies":1,"when":5},[2,2],{"title":3,"year":4},"Film",1999,["Date","2020-01-01"]]}]}
{"type":"chunk"}"#;
        assert_eq!(
            json_of(DocKind::Sveltekit, text),
            json!({"nodes": [{"movies": [{"title": "Film", "year": 1999}, {"title": "Film", "year": 1999}], "when": "2020-01-01"}]})
        );
        let page = Url::parse("https://a.test/movies/?page=2").unwrap();
        assert_eq!(sveltekit_url(&page).as_str(), "https://a.test/movies/__data.json?page=2");
        assert_eq!(sveltekit_url(&Url::parse("https://a.test/").unwrap()).as_str(), "https://a.test/__data.json");
        let chunked = "{\"type\":\"data\",\"nodes\":[{\"type\":\"data\",\"data\":[{\"rails\":1},[\"Promise\",2],1]}]}\n{\"type\":\"chunk\",\"id\":1,\"data\":[{\"sub\":1},[2],{\"id\":3},\"abc\"]}";
        assert_eq!(json_of(DocKind::Sveltekit, chunked), json!({"nodes": [{"rails": {"sub": [{"id": "abc"}]}}]}));
    }

    #[test]
    fn cyclic_devalue_data_terminates() {
        assert!(unflatten(&[json!({"self": 0})]).is_object());
    }

    #[test]
    fn nuxt_data() {
        assert_eq!(
            json_of(DocKind::Nuxt, r#"<script type="application/json" id="__NUXT_DATA__">[["Reactive",1],{"t":2},"x"]</script>"#),
            json!({"t": "x"})
        );
        assert_eq!(json_of(DocKind::Nuxt, r#"<script>window.__NUXT__={"data":[1]};x()</script>"#), json!({"data": [1]}));
    }

    #[test]
    fn json_ld_graphs_are_flattened() {
        let v = json_of(
            DocKind::Jsonld,
            r#"<script type="application/ld+json">{"@graph":[{"@type":"Movie","name":"A"}]}</script>
               <script type="application/ld+json">{"@type":"TVSeries","name":"B"}</script>"#,
        );
        assert_eq!(v[0]["name"], "A");
        assert_eq!(v[1]["name"], "B");
    }

    #[test]
    fn rss_items() {
        let v = json_of(
            DocKind::Rss,
            r#"<?xml version="1.0"?><rss><channel><title>Feed</title><item><title><![CDATA[A & B]]></title>
               <link>https://a.test/1</link><description>&lt;img src="https://a.test/p.jpg"&gt; Text</description>
               <enclosure url="https://a.test/v.mp4" type="video/mp4"/></item></channel></rss>"#,
        );
        assert_eq!(
            v["items"][0],
            json!({"title": "A & B", "link": "https://a.test/1", "description": "Text", "image": "https://a.test/p.jpg", "enclosure": "https://a.test/v.mp4"})
        );
    }
}
