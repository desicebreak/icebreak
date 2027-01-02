//! What a game's widget on a board shows, put together as Discord's client
//! does: the layout the app published (`GET /applications/{id}/widget-configs`),
//! filled in with what the app keeps of the person
//! (`GET /users/{id}/application-identities?with_profiles=true`).

use std::borrow::Cow;

use icebreak_model::chat::{GameCard, GameCardUnder, GameItem, GameStat};
use serde_json::Value;

use crate::ready;

/// How large a card's pictures are asked for, and decoded at most.
pub const ART: u32 = 512;
/// What the client shows for a value the app doesn't give.
const NONE: &str = "\u{2013}";

/// Whether an address is a game card's picture.
pub fn is_art(url: &str) -> bool {
    url.contains("/app-assets/") && url.ends_with(&format!("?size={ART}"))
        || url.ends_with(&art_query())
}

fn art_query() -> String {
    format!("width={ART}&height={ART}")
}

/// A field's value: words, or a picture's address.
enum Found<'a> {
    Words(Cow<'a, str>),
    Number(f64, bool),
    Picture(String),
}

/// What an app's fields are filled in from.
struct Source<'a> {
    application: &'a str,
    data: &'a Value,
    assets: &'a Value,
}

/// The card of `application` for the person whose `identities` these are, or
/// none when the app published no layout.
pub fn card(application: &str, configs: &Value, identities: &Value) -> Option<GameCard> {
    let configs = configs.as_array()?;
    let config = configs
        .iter()
        .find(|config| config["status"] == "published")
        .or_else(|| configs.first())?;
    let top = &config["surfaces"]["widget_top"]["components"];
    let bottom = &config["surfaces"]["widget_bottom"];
    if !top.is_object() && !bottom.is_object() {
        return None;
    }
    let source = Source {
        application,
        data: data(application, identities),
        assets: &config["resolved_assets"],
    };
    let subtitles = ["subtitle_1", "subtitle_2", "subtitle_3"]
        .iter()
        .filter_map(|key| source.line(&top[*key]))
        .collect();
    Some(GameCard {
        icon: None,
        title: source.line(&top["title"]),
        subtitles,
        picture: ["hero_image", "contained_image"]
            .iter()
            .find_map(|key| source.picture(&top[*key]["fields"]["image"])),
        under: source.under(bottom),
    })
}

/// What the app keeps of the person.
fn data<'a>(application: &str, identities: &'a Value) -> &'a Value {
    let of_app = identities["identities"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|identity| identity["application_id"] == application);
    of_app
        .flat_map(|identity| {
            let others = identity["profiles"].as_array().into_iter().flatten();
            std::iter::once(&identity["profile"]).chain(others)
        })
        .map(|profile| &profile["data"])
        .find(|data| data.is_object())
        .unwrap_or(&Value::Null)
}

impl<'a> Source<'a> {
    fn find(&self, field: &'a Value) -> Option<Found<'a>> {
        let key = field["value"].as_str()?;
        let shown = field["presentation_type"].as_str()?;
        match field["value_type"].as_str()? {
            "custom_string" if shown == "text" => Some(Found::Words(key.into())),
            "application_asset" => {
                let assets = self.assets.as_array()?;
                let asset = assets.iter().find(|asset| asset["key"] == key)?;
                let id = asset["asset_id"].as_str()?;
                let (cdn, application) = (ready::cdn(), self.application);
                Some(Found::Picture(format!(
                    "{cdn}/app-assets/{application}/{id}.webp?size={ART}"
                )))
            }
            "data" => self.datum(key, shown).or_else(|| {
                let fallback = &field["fallback"];
                fallback.is_object().then(|| self.find(fallback)).flatten()
            }),
            _ => None,
        }
    }

    /// The person's own `key`, when it's of the kind the field shows.
    fn datum(&self, key: &str, shown: &str) -> Option<Found<'a>> {
        let dynamic = self.data["dynamic"].as_array().into_iter().flatten();
        let value = dynamic
            .filter(|datum| datum["name"] == key)
            .map(|datum| &datum["value"])
            .next()
            .or_else(|| self.data["primary"].get(key))?;
        match shown {
            "text" => value.as_str().map(|words| Found::Words(words.into())),
            "number" => value.as_f64().map(|number| Found::Number(number, false)),
            "duration" => value.as_f64().map(|number| {
                // Milliseconds, but for the one Discord names in hours.
                let hours = key == "playtime_hours";
                Found::Number(if hours { number * 3_600_000.0 } else { number }, true)
            }),
            "image" => {
                let proxy = value["proxy_url"].as_str()?;
                let joint = if proxy.contains('?') { '&' } else { '?' };
                Some(Found::Picture(format!("{proxy}{joint}{}", art_query())))
            }
            _ => None,
        }
    }

    fn words(&self, field: &'a Value) -> Option<String> {
        match self.find(field)? {
            Found::Words(words) => Some(words.into_owned()),
            Found::Number(number, false) => Some(grouped(number)),
            Found::Number(ms, true) => Some(duration(ms)),
            Found::Picture(_) => None,
        }
    }

    fn number(&self, field: &'a Value) -> Option<f64> {
        match self.find(field)? {
            Found::Number(number, _) => Some(number),
            _ => None,
        }
    }

    fn picture(&self, field: &'a Value) -> Option<String> {
        match self.find(field)? {
            Found::Picture(url) => Some(url),
            _ => None,
        }
    }

    /// A line of text under its label: `Server: Europe`.
    fn line(&self, component: &'a Value) -> Option<String> {
        let fields = component.get("fields")?;
        let said = self.words(&fields["text"]);
        let label = self.words(&fields["label"]);
        if said.is_none() && label.is_none() {
            return None;
        }
        let said = said.filter(|said| !said.is_empty());
        let said = said.unwrap_or_else(|| NONE.to_owned());
        Some(match label.filter(|label| !label.is_empty()) {
            Some(label) => format!("{label}: {said}"),
            None => said,
        })
    }

    fn item(&self, component: &'a Value) -> Option<GameItem> {
        let fields = component.get("fields")?;
        Some(GameItem {
            picture: self.picture(&fields["image"]),
            name: self.words(&fields["name"])?,
            words: self.words(&fields["description"]),
        })
    }

    fn under(&self, surface: &'a Value) -> GameCardUnder {
        let parts = &surface["components"];
        match surface["layout"].as_str() {
            Some("widget_bottom_stats") => GameCardUnder::Stats(
                (1..=6)
                    .filter_map(|at| parts.get(format!("stat_{at}"))?.get("fields"))
                    .map(|fields| GameStat {
                        value: self
                            .words(&fields["value"])
                            .unwrap_or_else(|| NONE.to_owned()),
                        label: self.words(&fields["label"]),
                    })
                    .collect(),
            ),
            Some("widget_bottom_collection") => GameCardUnder::Items(
                (1..=4)
                    .filter_map(|at| self.item(parts.get(format!("item_{at}"))?))
                    .collect(),
            ),
            Some("widget_bottom_progress") => {
                let Some(goal) = self.item(&parts["objective"]) else {
                    return GameCardUnder::Nothing;
                };
                let fields = &parts["progress"]["fields"];
                let current = self.number(&fields["current"]).unwrap_or_default();
                let most = self.number(&fields["max"]);
                // Without a most it's the part done.
                let part = match most {
                    Some(most) if most > 0.0 => current / most,
                    Some(_) => 0.0,
                    None => current,
                };
                let percent = (part * 100.0).round().clamp(0.0, 100.0) as u8;
                let said = match most {
                    Some(most) => format!("{}/{}", grouped(current), grouped(most)),
                    None => format!("{percent}%"),
                };
                GameCardUnder::Progress {
                    goal,
                    said,
                    percent,
                }
            }
            _ => GameCardUnder::Nothing,
        }
    }
}

/// `1234567.5` as `1,234,567.5`, to at most three decimals.
fn grouped(number: f64) -> String {
    let said = format!("{:.3}", number.abs());
    let (whole, part) = said.split_once('.').unwrap_or((&said, ""));
    let mut out = String::with_capacity(said.len() + 4);
    if number < 0.0 {
        out.push('-');
    }
    for (at, digit) in whole.chars().enumerate() {
        if at > 0 && (whole.len() - at) % 3 == 0 {
            out.push(',');
        }
        out.push(digit);
    }
    let part = part.trim_end_matches('0');
    if !part.is_empty() {
        out.push('.');
        out.push_str(part);
    }
    out
}

/// Milliseconds as `2h 17m`.
fn duration(ms: f64) -> String {
    let minutes = (ms.max(0.0) / 60_000.0) as u64;
    match (minutes / 60, minutes % 60) {
        (0, minutes) => format!("{minutes}m"),
        (hours, 0) => format!("{}h", grouped(hours as f64)),
        (hours, minutes) => format!("{}h {minutes}m", grouped(hours as f64)),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn field(kind: &str, shown: &str, value: &str) -> Value {
        json!({"value_type": kind, "presentation_type": shown, "value": value})
    }

    fn stat(kind: &str, value: &str, label: &str) -> Value {
        json!({"fields": {"value": field("data", kind, value), "label": field("custom_string", "text", label)}})
    }

    fn identities(data: Value) -> Value {
        json!({"identities": [
            {"application_id": "1", "profile": {"data": {"primary": {"level": 3}}}},
            {"application_id": "20", "profile": {"username": "x", "data": data}},
        ]})
    }

    #[test]
    fn a_games_card_is_filled_in_with_what_it_keeps_of_someone() {
        let mut server = field("data", "text", "server");
        server["fallback"] = field("custom_string", "text", "Nowhere");
        let configs = json!([{"status": "draft"}, {
            "status": "published",
            "resolved_assets": [{"key": "hero", "asset_id": "77"}],
            "surfaces": {
                "widget_top": {"layout": "widget_top_hero", "components": {
                    "title": {"fields": {"text": field("data", "text", "nick")}},
                    "subtitle_1": {"fields": {"text": server, "label": field("custom_string", "text", "Server")}},
                    "hero_image": {"fields": {"image": field("application_asset", "image", "hero")}},
                }},
                "widget_bottom": {"layout": "widget_bottom_stats", "components": {
                    "stat_1": stat("number", "level", "Level"),
                    "stat_2": stat("duration", "playtime_hours", "Played"),
                    "stat_3": stat("text", "level", "Not words"),
                }},
            },
        }]);
        let data = json!({
            "primary": {"playtime_hours": 2.29},
            "dynamic": [{"name": "nick", "value": "Lewdy", "type": 1}, {"name": "level", "value": 12345, "type": 2}],
        });
        let card = card("20", &configs, &identities(data)).unwrap();
        assert_eq!(card.title.as_deref(), Some("Lewdy"));
        assert_eq!(card.subtitles, ["Server: Nowhere"]);
        let picture = card.picture.as_deref().unwrap();
        assert!(picture.ends_with("/app-assets/20/77.webp?size=512") && is_art(picture));
        let GameCardUnder::Stats(stats) = card.under else {
            panic!("stats");
        };
        let said: Vec<_> = stats.iter().map(|stat| stat.value.as_str()).collect();
        assert_eq!(said, ["12,345", "2h 17m", NONE]);
        assert_eq!(stats[0].label.as_deref(), Some("Level"));
    }

    #[test]
    fn a_goal_says_how_far_it_is() {
        let config = |max: bool| {
            let mut progress = json!({"current": field("data", "number", "have")});
            if max {
                progress["max"] = field("data", "number", "of");
            }
            json!([{"status": "published", "surfaces": {"widget_bottom": {
                "layout": "widget_bottom_progress",
                "components": {
                    "objective": {"fields": {"name": field("custom_string", "text", "Win")}},
                    "progress": {"fields": progress},
                },
            }}}])
        };
        for (max, data, words, at) in [
            (true, json!({"have": 3, "of": 12}), "3/12", 25),
            (true, json!({"have": 3, "of": 0}), "3/0", 0),
            (false, json!({"have": 0.4}), "40%", 40),
        ] {
            let card = card("20", &config(max), &identities(json!({"primary": data}))).unwrap();
            let GameCardUnder::Progress { said, percent, .. } = card.under else {
                panic!("progress");
            };
            assert_eq!((said.as_str(), percent), (words, at));
        }
        assert_eq!(card("20", &json!([]), &Value::Null), None);
        assert_eq!(card("20", &json!([{"surfaces": {}}]), &Value::Null), None);
    }
}
