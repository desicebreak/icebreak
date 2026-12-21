//! A search of messages as Discord takes it: the query string of
//! `GET /guilds/{id}/messages/search` or `GET /channels/{id}/messages/search`
//! that a query the search box read (`icebreak-model`'s `search`) becomes.

pub use icebreak_model::search::*;

/// When Discord's snowflakes start: 2015 began, in Unix milliseconds.
pub const DISCORD_EPOCH: u64 = 1_420_070_400_000;

/// The smallest snowflake made at a Unix time in milliseconds.
pub fn snowflake(ms: u64) -> u64 {
    ms.saturating_sub(DISCORD_EPOCH) << 22
}

/// The query string Discord takes for a query or a sort.
pub trait Params {
    fn params(&self) -> Vec<(&'static str, String)>;
}

impl Params for Sort {
    /// `sort_by` and `sort_order`, as Discord's client sends them.
    fn params(&self) -> Vec<(&'static str, String)> {
        let (by, order) = match self {
            Self::Newest => ("timestamp", "desc"),
            Self::Oldest => ("timestamp", "asc"),
            Self::Relevant => ("relevance", "desc"),
        };
        vec![("sort_by", by.to_owned()), ("sort_order", order.to_owned())]
    }
}

impl Params for Query {
    /// As the client builds it: each name where it first comes, its values
    /// once each, the words as one `content`, and the last date for each
    /// end as a snowflake. Keys alone ask nothing.
    fn params(&self) -> Vec<(&'static str, String)> {
        let mut named: Vec<(&'static str, Vec<String>)> = Vec::new();
        let mut add = |name: &'static str, value: String| {
            let index = named
                .iter()
                .position(|(known, _)| *known == name)
                .unwrap_or_else(|| {
                    named.push((name, Vec::new()));
                    named.len() - 1
                });
            let values = &mut named[index].1;
            if matches!(name, "min_id" | "max_id") {
                values.clear();
            }
            if !values.contains(&value) {
                values.push(value);
            }
        };
        for token in &self.tokens {
            match &token.kind {
                Kind::Key(_) => {}
                Kind::Text => add(
                    "content",
                    self.text[token.start..token.end].trim().to_owned(),
                ),
                Kind::Answer(_, Answer::Value(name, value)) => add(name, value.clone()),
                Kind::Answer(_, Answer::Channels(ids)) => {
                    for id in ids {
                        add("channel_id", id.clone());
                    }
                }
                Kind::Answer(_, Answer::Dates { min, max }) => {
                    if let Some(min) = min {
                        add("min_id", snowflake(*min).to_string());
                    }
                    if let Some(max) = max {
                        add("max_id", snowflake(*max).to_string());
                    }
                }
            }
        }
        let mut params = Vec::new();
        for (name, values) in named {
            if name == "content" {
                let content = values.join(" ").trim().to_owned();
                if !content.is_empty() {
                    params.push((name, content));
                }
            } else {
                params.extend(values.into_iter().map(|value| (name, value)));
            }
        }
        params
    }
}

#[cfg(test)]
mod tests;
