use super::*;

impl Names {
    /// Known users whose name starts with `query`, or has a later word that does,
    /// by id; any letter case.
    pub fn find_users(&self, query: &str) -> Vec<String> {
        let query = query.to_lowercase();
        let mut found: Vec<(bool, &String, String)> = self
            .users
            .iter()
            .filter_map(|(id, name)| {
                let lower = name.to_lowercase();
                let starts = lower.starts_with(&query);
                let later = lower
                    .split_whitespace()
                    .skip(1)
                    .any(|word| word.starts_with(&query));
                (starts || later).then(|| (!starts, name, id.to_string()))
            })
            .collect();
        found.sort();
        found.into_iter().map(|(_, _, id)| id).collect()
    }

    /// The known user whose username is `username`, any letter case, as a
    /// search's `from:` names them.
    pub fn user_called(&self, username: &str) -> Option<String> {
        self.usernames
            .iter()
            .find(|(_, known)| known.eq_ignore_ascii_case(username))
            .map(|(user, _)| user.to_string())
    }

    /// A user's display name or username, outside any server.
    pub fn user_name(&self, user: &str) -> Option<&str> {
        let user = id(user)?;
        self.touch(user);
        self.users.get(&user).map(String::as_str)
    }

    /// A user's username, such as `ann`.
    pub fn username(&self, user: &str) -> Option<&str> {
        self.usernames.get(&id(user)?).map(String::as_str)
    }

    /// A member's nickname in a server, when they set one.
    pub fn nickname(&self, guild: &str, user: &str) -> Option<&str> {
        self.nicknames
            .get(&member_key(guild, user)?)
            .map(String::as_str)
    }

    pub fn name(&self, guild: &str, user: &str) -> Option<&str> {
        let user_id = id(user)?;
        self.touch(user_id);
        id(guild)
            .and_then(|guild| self.nicknames.get(&(guild, user_id)))
            .or_else(|| self.users.get(&user_id))
            .map(String::as_str)
    }

    /// The address of the avatar Discord shows for a user: their server
    /// avatar in `guild`, else their own, else a default one.
    pub fn avatar(&self, guild: Option<&str>, user: &str) -> String {
        let user_id = id(user);
        if let Some(user_id) = user_id {
            self.touch(user_id);
        }
        if let Some(guild) = guild
            && let Some(hash) =
                member_key(guild, user).and_then(|key| self.member_avatars.get(&key))
        {
            return ready::member_avatar(guild, user, hash);
        }
        let hash = user_id.and_then(|user| self.avatars.get(&user));
        ready::avatar(user, hash.map(String::as_str))
    }

    /// Whether a user is one of Discord's own accounts.
    pub fn is_official(&self, user: &str) -> bool {
        id(user).is_some_and(|user| self.officials.contains(&user))
    }

    /// The server tag a user wears beside their name, if they do.
    pub fn server_tag(&self, user: &str) -> Option<&Tag> {
        let user = id(user)?;
        self.touch(user);
        self.tags.get(&user)
    }

    /// The address of the decoration a user wears around their avatar: the
    /// one they set for `guild` where they have one, else their own.
    pub fn decoration(&self, guild: Option<&str>, user: &str) -> Option<Arc<str>> {
        Some(self.collectible_picture(self.decoration_sku(guild, user)?))
    }

    /// The SKU behind [`Self::decoration`], which says when it changes
    /// without making the address.
    pub fn decoration_sku(&self, guild: Option<&str>, user: &str) -> Option<Id> {
        let user_id = id(user)?;
        self.touch(user_id);
        guild
            .and_then(|guild| member_key(guild, user))
            .and_then(|key| self.member_decorations.get(&key))
            .or_else(|| self.decorations.get(&user_id))
            .copied()
    }

    pub(super) fn collectible_picture(&self, sku: Id) -> Arc<str> {
        self.collectible_pictures
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .entry(sku)
            .or_insert_with(|| collectibles::picture(sku).into())
            .clone()
    }

    /// The nameplate a user equips, in `guild` or everywhere.
    pub fn nameplate(&self, guild: Option<&str>, user: &str) -> Option<Nameplate> {
        let plate = self.plate(guild, user)?;
        Some(plate.shown(self.collectible_picture(plate.sku)))
    }

    /// What [`Self::nameplate`] shows, which says when it changes without
    /// making the address.
    pub fn plate(&self, guild: Option<&str>, user: &str) -> Option<Plate> {
        let user_id = id(user)?;
        self.touch(user_id);
        guild
            .and_then(|guild| member_key(guild, user))
            .and_then(|key| self.member_nameplates.get(&key))
            .or_else(|| self.nameplates.get(&user_id))
            .copied()
    }

    /// The display name style a user draws their name with, in `guild` or
    /// everywhere.
    pub fn style(&self, guild: Option<&str>, user: &str) -> Option<Style> {
        let user_id = id(user)?;
        self.touch(user_id);
        guild
            .and_then(|guild| member_key(guild, user))
            .and_then(|key| self.member_styles.get(&key))
            .or_else(|| self.styles.get(&user_id))
            .copied()
    }

    /// The avatar hash [`Self::avatar`] makes a user's address from outside
    /// servers; none for one who set none.
    pub fn avatar_hash(&self, user: &str) -> Option<&str> {
        let user = id(user)?;
        self.touch(user);
        self.avatars.get(&user).map(String::as_str)
    }

    /// Discord Markdown for Icebreak: mentions, custom emoji and timestamps
    /// become text.
    pub fn render(&self, server: Option<&Server>, content: &str) -> String {
        self.render_tags(server, content)
    }

    /// What a tag shows as, when the client knows how: `tag` is what is between
    /// the angle brackets of a mention, an emoji, a time, a command or a place
    /// in a server, or `@everyone` or `@here`. A tag the client can't place
    /// shows as it was written, so none.
    pub fn tag_text(&self, server: Option<&Server>, tag: &str) -> Option<String> {
        if tag == "@everyone" || tag == "@here" {
            return Some(tag.to_owned());
        }
        let guild = server.map_or("", |server| server.id.as_str());
        self.tag(server, guild, tag)
    }

    /// [`Names::render`], with each tag shown as text: in order, with the
    /// text between them as it was typed.
    pub(super) fn render_tags(&self, server: Option<&Server>, content: &str) -> String {
        let guild = server.map_or("", |server| server.id.as_str());
        let mut rendered = String::with_capacity(content.len());
        let mut rest = content;
        while let Some(start) = rest.find('<') {
            rendered.push_str(&rest[..start]);
            rest = &rest[start..];
            let Some(end) = rest.find('>') else {
                break;
            };
            match self.tag(server, guild, &rest[1..end]) {
                Some(text) => {
                    rendered.push_str(&text);
                    rest = &rest[end + 1..];
                }
                None => {
                    rendered.push('<');
                    rest = &rest[1..];
                }
            }
        }
        rendered.push_str(rest);
        rendered
    }

    pub(super) fn tag(&self, server: Option<&Server>, guild: &str, tag: &str) -> Option<String> {
        let digits = |id: &str| !id.is_empty() && id.bytes().all(|byte| byte.is_ascii_digit());
        if let Some(id) = tag.strip_prefix("@&") {
            digits(id).then(|| {
                let name = server.and_then(|server| server.role_names.get(id));
                format!("@{}", name.map_or("role", String::as_str))
            })
        } else if let Some(id) = tag.strip_prefix("@!").or_else(|| tag.strip_prefix('@')) {
            digits(id).then(|| format!("@{}", self.name(guild, id).unwrap_or("Discord user")))
        } else if let Some(id) = tag.strip_prefix('#') {
            digits(id).then(|| {
                let name = server.and_then(|server| server.channel_name(id));
                format!("#{}", name.unwrap_or("channel"))
            })
        } else if let Some(emoji) = tag.strip_prefix("a:").or_else(|| tag.strip_prefix(':')) {
            let (name, id) = emoji.split_once(':')?;
            (digits(id) && !name.is_empty()).then(|| format!(":{name}:"))
        } else if let Some(time) = tag.strip_prefix("t:") {
            timestamp_tag(time)
        } else if let Some(command) = tag.strip_prefix('/') {
            let (name, id) = command.rsplit_once(':')?;
            (digits(id) && !name.is_empty()).then(|| format!("/{name}"))
        } else {
            let (guild, place) = tag.split_once(':')?;
            (guild == "id" || digits(guild)).then_some(())?;
            Some(
                match place.split(':').next()? {
                    "customize" => "Customize Community",
                    "browse" => "Browse Channels",
                    "guide" => "Server Guide",
                    "home" => "Server Home",
                    "linked-roles" => "Linked Roles",
                    _ => return None,
                }
                .to_owned(),
            )
        }
    }
}

/// `text` with each `<t:SECONDS>` or `<t:SECONDS:STYLE>` written as the
/// time it names, as [`Names::render`] writes them in messages; for text
/// that isn't rendered otherwise, such as a bio being written.
pub fn render_timestamps(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find("<t:") {
        out.push_str(&rest[..start]);
        let tag = &rest[start + 3..];
        let parsed = tag
            .find('>')
            .and_then(|end| Some((timestamp_tag(&tag[..end])?, end)));
        match parsed {
            Some((time, end)) => {
                out.push_str(&time);
                rest = &tag[end + 1..];
            }
            None => {
                out.push_str("<t:");
                rest = tag;
            }
        }
    }
    out.push_str(rest);
    out
}

/// A timestamp tag's inside, `SECONDS` or `SECONDS:STYLE`, as the time it
/// names; none for anything else, which Discord's client shows as written:
/// another style, or a time it can't place.
pub(super) fn timestamp_tag(tag: &str) -> Option<String> {
    let mut parts = tag.split(':');
    let seconds = parts.next()?;
    let digits = seconds.strip_prefix('-').unwrap_or(seconds);
    if digits.is_empty() || digits.len() > 17 || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let seconds = seconds.parse::<i64>().ok()?;
    chrono::DateTime::from_timestamp(seconds, 0)?;
    let style = parts.next();
    if style
        .is_some_and(|style| !matches!(style, "t" | "T" | "d" | "D" | "f" | "F" | "s" | "S" | "R"))
    {
        return None;
    }
    parts.next().is_none().then(|| timestamp(seconds, style))
}

/// How `<t:…>` timestamps write times and dates, as the app's settings
/// say: on a 12-hour clock or not, and a date's short and long forms, as
/// chrono formats such as `%d/%m/%Y` and `%-d %B %Y`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TimestampFormat {
    pub twelve_hour: bool,
    pub short_date: &'static str,
    pub long_date: &'static str,
}

impl TimestampFormat {
    /// Until the app says otherwise: day first, on a 24-hour clock.
    pub(super) const DEFAULT: Self = Self {
        twelve_hour: false,
        short_date: "%d/%m/%Y",
        long_date: "%-d %B %Y",
    };
}

pub(super) static TIMESTAMP_FORMAT: std::sync::RwLock<TimestampFormat> =
    std::sync::RwLock::new(TimestampFormat::DEFAULT);

/// Writes `<t:…>` timestamps in `format` from now on; the UI sets it at
/// start and when the clock or date format setting changes.
pub fn set_timestamp_format(format: TimestampFormat) {
    *TIMESTAMP_FORMAT
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = format;
}

/// A `<t:SECONDS:STYLE>` timestamp in the local time zone, as Discord's
/// client shows each style, here with dates day first on a 24-hour clock:
/// `t` 14:05, `T` 14:05:09, `d` 06/10/2026, `D` 6 October 2026, `f` (and no
/// style) 6 October 2026 14:05, `F` Tuesday, 6 October 2026 14:05, `s`
/// 06/10/2026 14:05, `S` 06/10/2026 14:05:09, `R` 3 hours ago. Messages
/// render once, so `R` says how long ago it was when the message arrived.
pub(super) fn timestamp(seconds: i64, style: Option<&str>) -> String {
    let format = *TIMESTAMP_FORMAT
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    timestamp_at(seconds, style, chrono::Local::now().timestamp(), format)
}

pub(super) fn timestamp_at(
    seconds: i64,
    style: Option<&str>,
    now: i64,
    format: TimestampFormat,
) -> String {
    let at = local(seconds);
    // Discord's client writes them in moment's LT, LTS, L, LL, LLL and
    // LLLL, in the user's locale.
    let (time, time_seconds) = if format.twelve_hour {
        ("%-I:%M %p", "%-I:%M:%S %p")
    } else {
        ("%H:%M", "%H:%M:%S")
    };
    let TimestampFormat {
        short_date,
        long_date,
        ..
    } = format;
    let pattern = match style {
        Some("t") => time.to_owned(),
        Some("T") => time_seconds.to_owned(),
        Some("d") => short_date.to_owned(),
        Some("D") => long_date.to_owned(),
        Some("F") => format!("%A, {long_date} {time}"),
        Some("s") => format!("{short_date} {time}"),
        Some("S") => format!("{short_date} {time_seconds}"),
        Some("R") => return relative(seconds - now),
        _ => format!("{long_date} {time}"),
    };
    at.format(&pattern).to_string()
}

/// `seconds` from now in Discord's words: `in 5 minutes`, `2 days ago`.
/// Discord's client asks moment's `fromNow` with its thresholds for seconds
/// and minutes moved up, so minutes count to 59 and seconds don't show:
/// each unit is rounded, and the next one starts where that rounds to its
/// threshold.
pub(super) fn relative(seconds: i64) -> String {
    let span = seconds.unsigned_abs() as f64;
    let days = span / 86_400.0;
    // moment's lengths of a month and a year, in days.
    let rounded = |units: f64| units.round() as u64;
    let (minutes, hours, whole_days) =
        (rounded(span / 60.0), rounded(span / 3600.0), rounded(days));
    let (months, years) = (rounded(days / 30.436_875), rounded(days / 365.242_5));
    let words = if rounded(span) < 60 {
        "a few seconds".to_owned()
    } else if minutes <= 1 {
        "a minute".to_owned()
    } else if minutes < 60 {
        format!("{minutes} minutes")
    } else if hours <= 1 {
        "an hour".to_owned()
    } else if hours < 22 {
        format!("{hours} hours")
    } else if whole_days <= 1 {
        "a day".to_owned()
    } else if whole_days < 26 {
        format!("{whole_days} days")
    } else if months <= 1 {
        "a month".to_owned()
    } else if months < 11 {
        format!("{months} months")
    } else if years <= 1 {
        "a year".to_owned()
    } else {
        format!("{years} years")
    };
    if seconds >= 0 {
        format!("in {words}")
    } else {
        format!("{words} ago")
    }
}

/// A day in Unix milliseconds as profiles show it, in the local time zone: `6 Oct 2026`.
pub fn date(ms: u64) -> String {
    local(i64::try_from(ms / 1000).unwrap_or(i64::MAX))
        .format("%-d %b %Y")
        .to_string()
}

pub(super) fn local(seconds: i64) -> chrono::DateTime<chrono::Local> {
    chrono::DateTime::from_timestamp(seconds, 0)
        .unwrap_or_default()
        .with_timezone(&chrono::Local)
}
