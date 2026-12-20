//! The clock and the calendar: `icebreak-text` has them all, and this module
//! adds what reaches into Discord's message module, which the text crate sits
//! below.

pub use icebreak_text::clock::*;

/// `text` with Discord's `<t:…>` timestamps written as times; as it is
/// without Discord.
pub fn render_timestamps(text: &str) -> String {
    #[cfg(feature = "discord")]
    return icebreak_discord::message::render_timestamps(text);
    #[cfg(not(feature = "discord"))]
    text.to_owned()
}

/// Writes the `<t:…>` timestamps in Discord messages on a 12-hour clock from
/// now on, or a 24-hour one, as the app's setting says, and their dates in
/// the format [`set_date_format`] set.
pub fn set_twelve_hour_clock(on: bool) {
    #[cfg(feature = "discord")]
    {
        let dates = format_for(on);
        icebreak_discord::message::set_timestamp_format(
            icebreak_discord::message::TimestampFormat {
                twelve_hour: on,
                short_date: dates.numeric(),
                long_date: dates.long(),
            },
        );
    }
    #[cfg(not(feature = "discord"))]
    let _ = on;
}
