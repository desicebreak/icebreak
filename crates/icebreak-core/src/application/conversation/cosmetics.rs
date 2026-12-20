//! Which of the cosmetics people wear show, as Settings → Appearance →
//! Profiles says. What's off is never asked for: the pictures the core
//! downloads, and the rows the window draws, go through these first, so an
//! effect, decoration or tag badge that's off is neither fetched nor
//! decoded. Nameplates have their own switch, `AppState::hide_nameplates`.

#[cfg(test)]
use crate::application::state::cosmetics::Cosmetics;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn off_leaves_out_each_cosmetic() {
        let off = Cosmetics {
            effects: false,
            decorations: false,
            moving: false,
            name_styles: false,
            name_colours: false,
            server_tags: false,
            badges: false,
            frames: false,
            background: false,
        };
        assert_eq!(off.decoration(Some("https://cdn/static")), None);
        assert_eq!(off.tag(Some(&"TAG")), None);
        assert_eq!(off.badges(vec!["a"]), None);
        assert_eq!(off.style(Some(1)), None);
        assert_eq!(off.colours(Some((1, Some(2)))), None);
        assert_eq!(off.effect(Some("sku")), None);
        assert_eq!(off.frame(Some("sku")), None);
        assert_eq!(off.background(Some("https://cdn/banner.png")), None);
    }

    #[test]
    fn on_shows_each_as_discord_gives_it() {
        let on = Cosmetics {
            effects: true,
            decorations: true,
            moving: true,
            name_styles: true,
            name_colours: true,
            server_tags: true,
            badges: true,
            frames: true,
            background: true,
        };
        assert_eq!(on.decoration(Some("url")), Some("url"));
        assert_eq!(on.tag(Some(&"TAG")), Some(&"TAG"));
        assert_eq!(on.badges(vec!["a"]), Some(vec!["a"]));
        assert_eq!(on.style(Some(1)), Some(1));
        assert_eq!(on.colours(Some((1, Some(2)))), Some((1, Some(2))));
        assert_eq!(on.effect(Some("sku")), Some("sku"));
        assert_eq!(on.background(Some("url")), Some("url"));
        // Every switch starts on.
        assert_eq!(Cosmetics::default(), on);
    }
}
