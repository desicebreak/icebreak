use super::*;

/// Every picture the three lists name, once each.
pub fn files<'a>(
    rail: Option<&'a RailTiles>,
    channels: Option<&'a ChannelRows>,
    members: Option<&'a MemberRows>,
) -> Vec<&'a TileArt> {
    let mut all: Vec<&TileArt> = Vec::new();
    if let Some(rail) = rail {
        all.extend(&rail.frame);
        all.extend(&rail.over);
        all.extend(rail.below.iter().chain(&rail.between));
        all.extend(rail.selected.frame.iter().chain(&rail.selected.over));
        all.extend(rail.folder_frame.iter().chain(&rail.folder_open_frame));
        all.extend(rail.foot.iter().chain(&rail.ground));
    }
    if let Some(channels) = channels {
        all.extend(&channels.frame);
        if let Some(Separator::Art { art, .. }) = &channels.separator {
            all.push(art);
        }
        all.extend(
            channels
                .selected
                .frame
                .iter()
                .chain(&channels.selected.after),
        );
        all.extend(channels.selected.prefix_art.iter().chain(&channels.foot));
        if let Some(Glyph::Art(art)) = &channels.meta.unread_glyph {
            all.push(art);
        }
        all.extend(&channels.headers.frame);
    }
    if let Some(members) = members {
        all.extend(&members.avatar.frame);
        all.extend(&members.frame);
        if let Some(Separator::Art { art, .. }) = &members.separator {
            all.push(art);
        }
        for glyph in members.status_glyphs.iter().flatten() {
            if let Glyph::Art(art) = glyph {
                all.push(art);
            }
        }
        all.extend(&members.headers.frame);
        all.extend(members.selected_frame.iter().chain(&members.selected_over));
        all.extend(&members.foot);
    }
    all
}

/// What a theme's lists need of the rest of it: a hidden rail needs the top
/// bar's workspaces to switch servers, the text rail and tiles can't both
/// draw the rail, and a file tree's lines don't survive tilted rows.
/// `layers` are the shared layer and the variant's, as written.
pub(in super::super) fn check_with(
    resolved: &super::super::package::Resolved,
    layers: [&serde_json::Map<String, Value>; 2],
    notes: &mut Vec<String>,
) -> Result<(), Error> {
    use super::super::chrome::{RailMode, TreeList};
    let layout = &resolved.layout;
    let workspaces = layers
        .iter()
        .filter_map(|layer| {
            layer
                .get("chrome")?
                .get("topbar")?
                .get("workspaces")?
                .as_f64()
        })
        .next_back()
        .unwrap_or(0.0);
    if layout.rail == Some(super::super::layout::RailSide::Hidden) && workspaces < 1.0 {
        return Err(Error(
            "\"layout.rail\" is \"hidden\" without \"chrome.topbar.workspaces\": nothing would switch servers".into(),
        ));
    }
    if layout.rail_tiles.is_some() {
        // A theme may hide its icons while keeping its tile settings.
        if matches!(
            resolved.chrome.rail,
            Some(RailMode::Text | RailMode::Hybrid)
        ) {
            return Err(Error(
                "\"layout.rail_tiles\" and a text rail (\"chrome.rail\") both draw the rail: pick one".into(),
            ));
        }
        if matches!(layout.rail, Some(super::super::layout::RailSide::Hidden)) {
            notes.push("\"layout.rail_tiles\" is ignored: the rail is hidden".into());
        }
    }
    if let Some(rows) = &layout.channel_rows
        && resolved.chrome.tree.contains(&TreeList::Channels)
    {
        if rows.tilt > 0.0 {
            return Err(Error(
                    "\"layout.channel_rows.tilt\" breaks the channel tree's lines: a tree's rows stay straight".into(),
                ));
        }
        if rows.fit_text {
            notes.push(
                "\"layout.channel_rows.fit_text\" with a channel tree leaves gaps in its lines"
                    .into(),
            );
        }
    }
    if let Some(rows) = &layout.member_rows {
        if resolved.chrome.tree.contains(&TreeList::Members) && rows.avatar.tilt > 0.0 {
            return Err(Error(
                "\"layout.member_rows.avatar.tilt\" breaks the member tree's lines: a tree's rows stay straight".into(),
            ));
        }
        if rows.meta.is_set() && !resolved.chrome.status.is_empty() {
            notes.push("\"layout.member_rows.meta\" replaces the status column (\"chrome.members.columns\")".into());
        }
    }
    Ok(())
}

/// The stable seed of an id: FNV-1a, kept to 31 bits so it stays a
/// positive `i32`. It doesn't change across restarts, reorders or theme switches.
pub fn seed(id: &str) -> i32 {
    let mut hash: u32 = 0x811c_9dc5;
    for byte in id.as_bytes() {
        hash ^= u32::from(*byte);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    (hash & 0x7fff_ffff) as i32
}
