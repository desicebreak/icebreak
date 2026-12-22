# Twemoji for Icebreak

The window draws emoji in `assets/fonts/twemoji-mozilla/TwemojiMozilla.ttf`,
`Twemoji.Mozilla.ttf` from the **v0.7.0** release of Mozilla's
[twemoji-colr](https://github.com/mozilla/twemoji-colr): Twemoji v14.0 (Unicode
14.0) packed as a COLR colour font, with the joins for flags, skin tones and ZWJ
sequences in it. The file is copied as published and the window carries it
(`crates/icebreak-rune-kit/src/fonts.rs`; how it's registered and why only the
emoji the text holds are read is there). An emoji newer than Unicode 14.0 isn't
in it, so Rune draws it with the system's emoji font, except a joined sequence
whose parts Twemoji has, which it draws as those parts.

## Licence

The artwork is licensed under **CC-BY 4.0**; the font's code and build are under
the **Apache License 2.0**. The full texts are in
`assets/licenses/twemoji/LICENSE-GRAPHICS` (CC-BY 4.0) and
`assets/licenses/twemoji/LICENSE-TWEMOJI-COLR.md` (the repository's own licence
file), and ship in releases as `licenses/twemoji-LICENSE-GRAPHICS` and
`licenses/twemoji-colr-LICENSE.md`.

- **Title:** Twemoji, as twemoji-colr packs it
- **Authors:** Twitter and the Twemoji contributors and designers listed in the
  [twemoji-colr README](https://github.com/mozilla/twemoji-colr#readme);
  the font by Mozilla
- **Source:** https://github.com/mozilla/twemoji-colr, release v0.7.0
- **Licence:** CC-BY 4.0, https://creativecommons.org/licenses/by/4.0/ (artwork);
  Apache-2.0 (code)
- **Changes:** none; the file is copied as published.

`scripts/release_package.py` puts these licences and this attribution beside the
other dependencies' in each package's `licenses/` folder and `THIRD-PARTY.json`.

## Updating

Replace `assets/fonts/twemoji-mozilla/TwemojiMozilla.ttf` with the new
release's `Twemoji.Mozilla.ttf` and `assets/licenses/twemoji/LICENSE-TWEMOJI-COLR.md`
with its `LICENSE.md`. Set `BUNDLED` in `scripts/discord-emoji-names` to the
Unicode version the new font draws, and run it. Update the release and Twemoji version on this page and
`version` in `scripts/release_package.py`. If the font's family name changes,
`TWEMOJI` in `crates/icebreak-rune-kit/src/fonts.rs` follows it.
