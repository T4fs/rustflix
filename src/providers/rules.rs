//! Extraction rules, the small language blueprints are written in.
//!
//! | Rule                    | Meaning                                                      |
//! |-------------------------|--------------------------------------------------------------|
//! | `h3.title`              | text of the first match (same as `css:h3.title`)             |
//! | `img@data-src`          | an attribute; `@html` is the inner HTML                      |
//! | `@href`                 | an attribute of the element itself                           |
//! | `json:data.items[*].id` | dot path; `[*]` is every element, `..key` searches all levels |
//! | `regex:"file":"([^"]+)` | first group of a pattern on the raw text                     |
//! | `const:Movie`           | fixed text                                                   |
//!
//! A list tries its rules in order. An object adds clean-up: `{"rule": ..., "regex": ..., "template": "https://x/{value}"}`.

use regex::Regex;
use scraper::{ElementRef, Selector};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::HashMap,
    sync::{LazyLock, Mutex, PoisonError},
};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Rule {
    Text(String),
    Any(Vec<Rule>),
    Full(RuleSpec),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RuleSpec {
    pub rule: Box<Rule>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub regex: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub template: Option<String>,
}

impl From<&str> for Rule {
    fn from(s: &str) -> Self {
        Self::Text(s.to_string())
    }
}

/// A place in a page: an HTML element or a JSON value.
#[derive(Clone, Copy)]
pub enum Node<'a> {
    Html(ElementRef<'a>),
    Json(&'a Value),
}

enum Parsed<'r> {
    Css(&'r str, Option<&'r str>),
    Json(&'r str),
    Regex(&'r str),
    Const(&'r str),
}

fn parse(rule: &str) -> Parsed<'_> {
    if let Some(r) = rule.strip_prefix("json:") {
        return Parsed::Json(r.trim());
    }
    if let Some(r) = rule.strip_prefix("regex:") {
        return Parsed::Regex(r);
    }
    if let Some(r) = rule.strip_prefix("const:") {
        return Parsed::Const(r);
    }
    let css = rule.strip_prefix("css:").unwrap_or(rule).trim();
    match css.rsplit_once('@') {
        Some((sel, attr)) => Parsed::Css(sel.trim(), Some(attr.trim())),
        None => Parsed::Css(css, None),
    }
}

/// Compiled patterns are reused: a page applies the same few rules to every card.
pub fn regex(pattern: &str) -> Option<Regex> {
    static CACHE: LazyLock<Mutex<HashMap<String, Option<Regex>>>> = LazyLock::new(Mutex::default);
    let mut cache = CACHE.lock().unwrap_or_else(PoisonError::into_inner);
    if cache.len() > 500 {
        cache.clear();
    }
    cache
        .entry(pattern.to_string())
        .or_insert_with(|| regex::RegexBuilder::new(pattern).size_limit(1 << 20).build().ok())
        .clone()
}

/// Reports the first mistake in a rule, in words for the blueprint editor.
pub fn check(rule: &Rule) -> std::result::Result<(), String> {
    match rule {
        Rule::Any(list) => list.iter().try_for_each(check),
        Rule::Full(spec) => {
            if let Some(re) = &spec.regex {
                regex(re).ok_or_else(|| format!("invalid pattern: {re}"))?;
            }
            check(&spec.rule)
        }
        Rule::Text(text) => match parse(text) {
            Parsed::Css("", Some(_)) | Parsed::Json(_) | Parsed::Const(_) => Ok(()),
            Parsed::Css(sel, _) => Selector::parse(sel).map(|_| ()).map_err(|_| format!("invalid CSS selector: {sel}")),
            Parsed::Regex(re) => regex(re).map(|_| ()).ok_or_else(|| format!("invalid pattern: {re}")),
        },
    }
}

pub fn squeeze(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn element_value(el: ElementRef, attr: Option<&str>) -> Option<String> {
    let v = match attr {
        None | Some("text") => squeeze(&el.text().collect::<Vec<_>>().join(" ")),
        Some("html") => el.inner_html(),
        // The first, usually the only, address of a srcset.
        Some(a @ ("srcset" | "data-srcset")) => el.value().attr(a)?.split_whitespace().next()?.trim_end_matches(',').to_string(),
        Some(a) => el.value().attr(a)?.trim().to_string(),
    };
    // Inline placeholders of lazy-loaded pictures are never the wanted value.
    (!v.is_empty() && !v.starts_with("data:image")).then_some(v)
}

fn json_text(v: &Value) -> Option<String> {
    match v {
        Value::String(s) if !s.trim().is_empty() => Some(s.trim().to_string()),
        Value::Number(n) => Some(n.to_string()),
        Value::Bool(b) => Some(b.to_string()),
        // `{"name": "Drama"}` and localized titles.
        Value::Object(o) => ["name", "title", "english", "en", "romaji", "url", "value", "large", "medium"]
            .iter()
            .find_map(|k| o.get(*k).filter(|v| !v.is_object()).and_then(json_text)),
        _ => None,
    }
}

enum Step {
    Key(String),
    Index(usize),
    All,
    Deep(String),
}

fn steps(path: &str) -> Vec<Step> {
    let path = path.trim().trim_start_matches('$');
    let mut out = Vec::new();
    let mut chars = path.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        match c {
            '.' => {
                let deep = chars.next_if(|(_, c)| *c == '.').is_some();
                let from = chars.peek().map_or(path.len(), |(i, _)| *i);
                let len = path[from..].find(['.', '[']).unwrap_or(path.len() - from);
                let key = path[from..from + len].to_string();
                while chars.next_if(|(i, _)| *i < from + len).is_some() {}
                if !key.is_empty() {
                    out.push(if deep { Step::Deep(key) } else if key == "*" { Step::All } else { Step::Key(key) });
                }
            }
            '[' => {
                let len = path[i..].find(']').unwrap_or(path.len() - i);
                let inner = path[i + 1..i + len].trim().trim_matches(['\'', '"']);
                while chars.next_if(|(j, _)| *j <= i + len).is_some() {}
                out.push(match inner.parse() {
                    Ok(n) => Step::Index(n),
                    Err(_) if inner == "*" || inner.is_empty() => Step::All,
                    Err(_) => Step::Key(inner.to_string()),
                });
            }
            _ => {
                let len = path[i..].find(['.', '[']).unwrap_or(path.len() - i);
                let key = path[i..i + len].to_string();
                while chars.next_if(|(j, _)| *j < i + len).is_some() {}
                out.push(if key == "*" { Step::All } else { Step::Key(key) });
            }
        }
    }
    out
}

fn collect_deep<'a>(v: &'a Value, key: &str, out: &mut Vec<&'a Value>) {
    match v {
        Value::Object(o) => {
            for (k, child) in o {
                if k == key {
                    out.push(child);
                }
                collect_deep(child, key, out);
            }
        }
        Value::Array(a) => a.iter().for_each(|c| collect_deep(c, key, out)),
        _ => {}
    }
}

/// Evaluates a dot path. An empty path (or `$`) is the value itself.
pub fn json_path<'a>(root: &'a Value, path: &str) -> Vec<&'a Value> {
    let mut current = vec![root];
    for step in steps(path) {
        let mut next = Vec::new();
        for v in current {
            match &step {
                Step::Key(k) => match v {
                    Value::Object(o) => next.extend(o.get(k)),
                    // `items.title` on a list means the title of every entry.
                    Value::Array(a) => next.extend(a.iter().filter_map(|e| e.get(k))),
                    _ => {}
                },
                Step::Index(i) => next.extend(v.get(i)),
                Step::All => match v {
                    Value::Array(a) => next.extend(a),
                    Value::Object(o) => next.extend(o.values()),
                    _ => {}
                },
                Step::Deep(k) => collect_deep(v, k, &mut next),
            }
        }
        current = next;
    }
    current
}

impl Rule {
    /// Every value the rule finds below `node`, in document order.
    pub fn values(&self, node: Node) -> Vec<String> {
        match self {
            Self::Any(list) => list.iter().map(|r| r.values(node)).find(|v| !v.is_empty()).unwrap_or_default(),
            Self::Full(spec) => spec
                .rule
                .values(node)
                .into_iter()
                .filter_map(|v| {
                    let v = match &spec.regex {
                        Some(re) => {
                            let c = regex(re)?.captures(&v)?.get(1).map(|m| m.as_str().to_string());
                            c.or_else(|| regex(re)?.find(&v).map(|m| m.as_str().to_string()))?
                        }
                        None => v,
                    };
                    Some(match &spec.template {
                        Some(t) => t.replace("{value}", &v),
                        None => v,
                    })
                })
                .collect(),
            Self::Text(text) => match (parse(text), node) {
                (Parsed::Const(c), _) => vec![c.to_string()],
                (Parsed::Css("", attr), Node::Html(el)) => element_value(el, attr).into_iter().collect(),
                (Parsed::Css(sel, attr), Node::Html(el)) => Selector::parse(sel)
                    .map(|s| el.select(&s).filter_map(|e| element_value(e, attr)).collect())
                    .unwrap_or_default(),
                (Parsed::Json(path), Node::Json(v)) => json_path(v, path)
                    .into_iter()
                    .flat_map(|v| match v {
                        Value::Array(a) => a.iter().filter_map(json_text).collect::<Vec<_>>(),
                        other => json_text(other).into_iter().collect(),
                    })
                    .collect(),
                (Parsed::Regex(re), node) => {
                    let text = match node {
                        Node::Html(el) => el.html(),
                        Node::Json(v) => v.to_string(),
                    };
                    regex(re)
                        .map(|re| {
                            re.captures_iter(&text)
                                .filter_map(|c| c.get(1).or(c.get(0)).map(|m| m.as_str().to_string()))
                                .collect()
                        })
                        .unwrap_or_default()
                }
                _ => Vec::new(),
            },
        }
    }

    pub fn first(&self, node: Node) -> Option<String> {
        self.values(node).into_iter().next()
    }

    /// The elements or JSON entries the rule selects, for lists such as cards and episodes.
    pub fn nodes<'a>(&self, node: Node<'a>) -> Vec<Node<'a>> {
        match self {
            Self::Any(list) => list.iter().map(|r| r.nodes(node)).find(|v| !v.is_empty()).unwrap_or_default(),
            Self::Full(spec) => spec.rule.nodes(node),
            Self::Text(text) => match (parse(text), node) {
                (Parsed::Css(sel, _), Node::Html(el)) => {
                    Selector::parse(sel).map(|s| el.select(&s).map(Node::Html).collect()).unwrap_or_default()
                }
                (Parsed::Json(path), Node::Json(v)) => json_path(v, path)
                    .into_iter()
                    .flat_map(|v| match v {
                        Value::Array(a) => a.iter().collect::<Vec<_>>(),
                        other => vec![other],
                    })
                    .map(Node::Json)
                    .collect(),
                _ => Vec::new(),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use scraper::Html;
    use serde_json::json;

    #[test]
    fn json_paths() {
        let v = json!({"data": {"list": [{"t": "a", "g": [{"name": "x"}]}, {"t": "b"}], "odd key": 5}});
        let get = |p: &str| json_path(&v, p).into_iter().cloned().collect::<Vec<_>>();
        assert_eq!(get("data.list[*].t"), [json!("a"), json!("b")]);
        assert_eq!(get("$.data.list[1].t"), [json!("b")]);
        assert_eq!(get("data.list.t"), [json!("a"), json!("b")]);
        assert_eq!(get("data['odd key']"), [json!(5)]);
        assert_eq!(get("..t"), [json!("a"), json!("b")]);
        assert_eq!(get("$"), [v.clone()]);
        assert!(get("data.nope.t").is_empty());
        assert_eq!(Rule::from("json:data.list[*].g").values(Node::Json(&v)), ["x"]);
    }

    #[test]
    fn css_rules() {
        let doc = Html::parse_document(
            r#"<div class="c"><a href="/m/1"><img src="data:image/gif;base64,AA" data-src="/p.webp"><h3> The
               <b>Film</b></h3></a></div>"#,
        );
        let card = Rule::from(".c").nodes(Node::Html(doc.root_element()))[0];
        let first = |r: &str| Rule::from(r).first(card);
        assert_eq!(first("h3").as_deref(), Some("The Film"));
        assert_eq!(first("a@href").as_deref(), Some("/m/1"));
        assert_eq!(first("@class").as_deref(), Some("c"));
        assert_eq!(first("img@src"), None);
        assert_eq!(first("const:HD").as_deref(), Some("HD"));
        assert_eq!(first("regex:/m/(\\d+)").as_deref(), Some("1"));
        let fallback: Rule = serde_json::from_value(json!(["img@data-lazy", "img@src", "img@data-src"])).unwrap();
        assert_eq!(fallback.first(card).as_deref(), Some("/p.webp"));
        let full: Rule = serde_json::from_value(json!({"rule": "a@href", "regex": "(\\d+)", "template": "id-{value}"})).unwrap();
        assert_eq!(full.first(card).as_deref(), Some("id-1"));
    }

    #[test]
    fn mistakes_are_named() {
        assert!(check(&Rule::from("div[")).unwrap_err().contains("div["));
        assert!(check(&Rule::from("regex:(")).is_err());
        assert!(check(&Rule::Any(vec!["a@href".into(), "json:x".into(), "@href".into()])).is_ok());
    }
}
