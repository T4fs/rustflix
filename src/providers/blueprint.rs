//! The editable JSON description of a website or JSON API ("Connection Blueprint").

use super::{
    MediaType,
    documents::DocKind,
    rules::{self, Rule},
};
use crate::{
    error::{AppError, Result},
    net,
};
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use url::Url;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Resolver {
    /// Look for media addresses in the watch page and the players it embeds.
    #[default]
    DirectRegex,
    /// `stream_url_template` answers with JSON.
    JsonApi,
    /// Open the watch page in a headless browser and note what the player requests.
    HeadlessSniff,
}

/// One template for every type (with `{type}`), or one per type.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum CatalogTemplate {
    One(String),
    PerType(BTreeMap<MediaType, String>),
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Endpoints {
    pub home: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub search_url_template: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub catalog_url_template: Option<CatalogTemplate>,
    /// Without it, the item id itself is the address of the title's page.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail_url_template: Option<String>,
    /// For APIs that list episodes separately.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub episodes_url_template: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stream_url_template: Option<String>,
}

macro_rules! extractors {
    ($($(#[$doc:meta])* $name:ident),* $(,)?) => {
        #[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
        #[serde(default, deny_unknown_fields)]
        pub struct Extractors {
            $($(#[$doc])* #[serde(skip_serializing_if = "Option::is_none")] pub $name: Option<Rule>,)*
        }

        impl Extractors {
            fn all(&self) -> Vec<(&'static str, &Rule)> {
                let mut out = Vec::new();
                $(if let Some(r) = &self.$name { out.push((stringify!($name), r)); })*
                out
            }
        }
    };
}

extractors! {
    /// The repeating element of a list page. Everything up to `card_genres` is read inside one card.
    cards,
    id,
    title,
    poster,
    year,
    badge,
    rating,
    card_synopsis,
    card_backdrop,
    card_type,
    card_genres,
    /// Everything from here on is read from the title's own page.
    detail_title,
    detail_poster,
    backdrop,
    synopsis,
    detail_year,
    detail_rating,
    genres,
    cast,
    /// Optional containers around `episodes`.
    seasons,
    season_number,
    episodes,
    episode_id,
    episode_number,
    episode_season,
    episode_title,
    episode_thumbnail,
    /// Read from the watch page or the stream API.
    streams,
    embed_or_stream_url,
    stream_label,
    stream_audio,
    subtitle_url,
    subtitle_label,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Blueprint {
    #[serde(default = "one")]
    pub version: u32,
    pub base_url: String,
    #[serde(default)]
    pub display_name: String,
    #[serde(default)]
    pub media_types: Vec<MediaType>,
    #[serde(default)]
    pub headers: BTreeMap<String, String>,
    /// Lets this connection reach addresses inside the home network.
    #[serde(default)]
    pub allow_private_network: bool,
    /// Where list pages keep their data.
    #[serde(default)]
    pub document: DocKind,
    /// Where the title page keeps its data; the same as `document` unless set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail_document: Option<DocKind>,
    #[serde(default)]
    pub endpoints: Endpoints,
    #[serde(default)]
    pub extractors: Extractors,
    #[serde(default)]
    pub stream_resolver: Resolver,
}

fn one() -> u32 {
    1
}

const QUERY: &AsciiSet = &NON_ALPHANUMERIC.remove(b'-').remove(b'_').remove(b'.').remove(b'~');

/// Fills `{name}` placeholders. Values are percent-encoded, except ids that are paths or addresses themselves.
pub fn fill(template: &str, values: &[(&str, &str)]) -> String {
    let mut out = template.to_string();
    for (name, value) in values {
        let is_address = value.contains('/');
        let encoded = if is_address { (*value).to_string() } else { utf8_percent_encode(value, QUERY).to_string() };
        out = out.replace(&format!("{{{name}}}"), &encoded);
    }
    out
}

impl Blueprint {
    pub fn base(&self) -> Result<Url> {
        net::parse_url(&self.base_url, self.allow_private_network)
    }

    pub fn validate(&self) -> Result<()> {
        self.base()?;
        for (name, rule) in self.extractors.all() {
            rules::check(rule).map_err(|e| AppError::BadRequest(format!("extractors.{name}: {e}")))?;
        }
        Ok(())
    }

    /// Resolves a template or path against the base address.
    pub fn resolve(&self, address: &str) -> Result<Url> {
        let url = self.base()?.join(address).map_err(|_| AppError::BadRequest(format!("Bad address: {address}")))?;
        net::check_url(&url, self.allow_private_network)?;
        Ok(url)
    }

    pub fn catalog_url(&self, media_type: MediaType, page: u32) -> Option<Result<Url>> {
        let template = match self.endpoints.catalog_url_template.as_ref()? {
            CatalogTemplate::One(t) => t,
            CatalogTemplate::PerType(map) => map.get(&media_type)?,
        };
        Some(self.resolve(&fill(template, &[("type", media_type.as_str()), ("page", &page.to_string())])))
    }

    /// Whether asking for page 2 of a template gives something else than page 1.
    pub fn pages(template: &str) -> bool {
        template.contains("{page}")
    }

    pub fn detail_url(&self, id: &str) -> Result<Url> {
        let template = self.endpoints.detail_url_template.as_deref().unwrap_or("{id}");
        self.resolve(&fill(template, &[("id", id)]))
    }

    pub fn detail_kind(&self) -> DocKind {
        self.detail_document.unwrap_or(self.document)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn bp(extra: serde_json::Value) -> Blueprint {
        let mut v = json!({"base_url": "https://a.test/app/"});
        v.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        serde_json::from_value(v).unwrap()
    }

    #[test]
    fn templates() {
        let b = bp(json!({"endpoints": {"catalog_url_template": {"movie": "/movies?p={page}"}, "detail_url_template": "/api/{id}"}}));
        assert_eq!(b.catalog_url(MediaType::Movie, 2).unwrap().unwrap().as_str(), "https://a.test/movies?p=2");
        assert!(b.catalog_url(MediaType::Tv, 1).is_none());
        assert_eq!(b.detail_url("a b?").unwrap().as_str(), "https://a.test/api/a%20b%3F");
        assert_eq!(bp(json!({})).detail_url("/m/1?x=1").unwrap().as_str(), "https://a.test/m/1?x=1");
        assert_eq!(fill("/s?q={query}&p={page}", &[("query", "a&b c"), ("page", "1")]), "/s?q=a%26b%20c&p=1");
    }

    #[test]
    fn item_ids_cannot_reach_the_home_network() {
        let b = bp(json!({}));
        assert!(b.detail_url("http://192.168.1.1/admin").is_err());
        assert!(b.detail_url("//127.0.0.1:8080/api/settings").is_err());
        assert!(b.detail_url("file:///c:/windows").is_err());
    }

    #[test]
    fn mistakes_point_at_the_field() {
        let b = bp(json!({"extractors": {"cards": "div["}}));
        assert!(b.validate().unwrap_err().to_string().starts_with("extractors.cards"));
        let unknown: std::result::Result<Blueprint, _> =
            serde_json::from_value(json!({"base_url": "https://a.test", "extractors": {"card": "x"}}));
        assert!(unknown.unwrap_err().to_string().contains("unknown field `card`"));
    }

    #[test]
    fn export_round_trip() {
        let b = bp(json!({"extractors": {"poster": ["img@data-src", "img@src"]}, "stream_resolver": "headless_sniff"}));
        assert_eq!(serde_json::from_value::<Blueprint>(serde_json::to_value(&b).unwrap()).unwrap(), b);
    }
}
