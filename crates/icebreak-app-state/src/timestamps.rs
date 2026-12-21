//! Discord's `<t:…>` timestamps in the person's clock: `icebreak-text` has the clock and the
//! calendar, and this module adds what reaches into Discord's message module, which the text
//! crate sits below.

/// `text` with Discord's `<t:…>` timestamps written as times; as it is
/// without Discord.
pub fn render_timestamps(text: &str) -> String {
    #[cfg(feature = "discord")]
    return icebreak_discord_proto::message::render_timestamps(text);
    #[cfg(not(feature = "discord"))]
    text.to_owned()
}

/// Writes the `<t:…>` timestamps in Discord messages on a 12-hour clock from
/// now on, or a 24-hour one, as the app's setting says, and their dates in
/// the format [`icebreak_text::clock::set_date_format`] set.
pub fn set_twelve_hour_clock(on: bool) {
    #[cfg(feature = "discord")]
    {
        let dates = icebreak_text::clock::format_for(on);
        icebreak_discord_proto::message::set_timestamp_format(
            icebreak_discord_proto::message::TimestampFormat {
                twelve_hour: on,
                short_date: dates.numeric(),
                long_date: dates.long(),
            },
        );
    }
    #[cfg(not(feature = "discord"))]
    let _ = on;
}
