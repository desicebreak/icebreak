use super::*;
use icebreak_model::chat::{CustomEmoji, EMOJI_PICTURE_SIZE};

/// The Discord route a link names, when Icebreak can open it itself.
pub fn discord_route(link: &str) -> Option<DiscordRoute> {
    icebreak_discord_proto::link::parse(link)
}

/// A link Icebreak can open itself, written as one word, as
/// [`icebreak_discord_proto::link::parse_written`] writes it.
pub fn discord_link(link: &str) -> Option<String> {
    icebreak_discord_proto::link::parse_written(link).map(|(_, link)| link)
}

/// How many coded links Discord's client takes from one message.
pub(super) const CODED_LINKS: usize = 10;

/// The hosts a link may be written without `http://` for, at a word's
/// start, as Discord's client reads them: its invite, template and web
/// hosts.
pub(super) const BARE_HOSTS: [&str; 4] =
    ["discord.gg", "discord.new", "discord.com", "discordapp.com"];

/// The invite codes linked in `body`, each once and in order, as Discord's
/// client finds them for its invite cards: code blocks and spans left out,
/// a link ending at a space or one of `"()[]<>` and losing trailing
/// punctuation, `discord.gg/...` taken without its `https://`, and a link
/// in `<...>` still taken. At most 10, as the client takes.
pub fn invite_codes(body: &str) -> Vec<String> {
    {
        if !body
            .as_bytes()
            .windows(7)
            .any(|word| word.eq_ignore_ascii_case(b"discord"))
        {
            return Vec::new();
        }
        let text = without_code(body);
        let mut codes: Vec<String> = Vec::new();
        let mut at = 0;
        while at < text.len() && codes.len() < CODED_LINKS {
            let rest = &text[at..];
            let schemed = ["http://", "https://"].iter().any(|scheme| {
                rest.get(..scheme.len())
                    .is_some_and(|start| start.eq_ignore_ascii_case(scheme))
            });
            // Unblanked text sits on the same characters as `body`'s.
            let bare = !schemed
                && BARE_HOSTS.iter().any(|host| rest.starts_with(host))
                && body[..at]
                    .chars()
                    .next_back()
                    .is_none_or(char::is_whitespace);
            if !schemed && !bare {
                at += rest.chars().next().map_or(1, char::len_utf8);
                continue;
            }
            let end = rest
                .find(|c: char| {
                    c.is_whitespace() || matches!(c, '"' | '(' | ')' | '[' | ']' | '<' | '>')
                })
                .unwrap_or(rest.len());
            let link =
                rest[..end].trim_end_matches(['.', ',', ';', ':', '?', '\'', '*', '_', '~', '|']);
            let link = if bare {
                format!("http://{link}")
            } else {
                link.to_owned()
            };
            if let Some((DiscordRoute::Invite { code }, _)) =
                icebreak_discord_proto::link::parse_written(&link)
                && !codes.contains(&code)
            {
                codes.push(code);
            }
            at += end.max(1);
        }
        codes
    }
}

/// `body` with its code blanked to spaces, as Discord's client blanks it
/// before looking for links: a block in three or more backticks, to the
/// next three or the end, and a span in one or two.
pub(super) fn without_code(body: &str) -> String {
    let mut text = body.as_bytes().to_vec();
    let ticks = |at: usize| {
        body.as_bytes()[at..]
            .iter()
            .take_while(|&&b| b == b'`')
            .count()
    };
    let mut at = 0;
    while at < text.len() {
        if text[at] != b'`' {
            at += 1;
            continue;
        }
        let opening = ticks(at);
        let end = if opening >= 3 {
            let mut look = at + opening;
            loop {
                if look >= text.len() {
                    break Some(text.len());
                }
                let run = ticks(look);
                if run >= 3 {
                    break Some(look + run);
                }
                look += run.max(1);
            }
        } else {
            // The span's ticks, its text without a tick, then as many
            // ticks again and no more.
            let inside = at + opening;
            let text_end = inside
                + body.as_bytes()[inside..]
                    .iter()
                    .take_while(|&&b| b != b'`')
                    .count();
            (text_end > inside && text_end < text.len() && ticks(text_end) == opening)
                .then_some(text_end + opening)
        };
        match end {
            Some(end) => {
                text[at..end].fill(b' ');
                at = end;
            }
            None => at += 1,
        }
    }
    // Only whole characters became spaces, between backticks.
    String::from_utf8(text).unwrap_or_default()
}

/// A custom status or what someone is doing, as it shows: the address of the
/// picture of the custom emoji it starts with, and its words. See
/// `icebreak_discord_proto::member_list::activity`.
pub fn status_parts(status: &str) -> (Option<String>, &str) {
    if let Some((emoji, words)) = icebreak_discord_proto::member_list::status_emoji(status) {
        return (emoji_picture(&emoji.id), words);
    }
    (None, status)
}

/// `text` with each custom emoji in Discord's markup (`<:name:id>`,
/// `<a:name:id>`) written as the timeline writes it, `:name:`, and those
/// emoji, each once, with their pictures: what a plugin's replacement says
/// draws as a message's own emoji do. Text without any comes back as it was.
pub fn emoji_markup(text: &str) -> (String, Vec<icebreak_model::chat::CustomEmoji>) {
    {
        let found = icebreak_discord_proto::message::custom_emoji(text);
        if found.is_empty() {
            return (text.to_owned(), Vec::new());
        }
        let mut shown = text.to_owned();
        let emoji = found
            .into_iter()
            .map(|emoji| {
                let named = format!(":{}:", emoji.name);
                for markup in [
                    format!("<:{}:{}>", emoji.name, emoji.id),
                    format!("<a:{}:{}>", emoji.name, emoji.id),
                ] {
                    shown = shown.replace(&markup, &named);
                }
                CustomEmoji {
                    text: named,
                    picture: icebreak_discord_proto::ready::custom_emoji(
                        &emoji.id,
                        emoji.animated,
                        EMOJI_PICTURE_SIZE,
                    ),
                    id: emoji.id,
                    animated: emoji.animated,
                    usable: true,
                }
            })
            .collect();
        (shown, emoji)
    }
}

/// The address of a custom emoji's picture; none in a build without Discord.
pub fn emoji_picture(id: &str) -> Option<String> {
    Some(icebreak_discord_proto::ready::custom_emoji(
        id,
        false,
        icebreak_model::chat::EMOJI_PICTURE_SIZE,
    ))
}
