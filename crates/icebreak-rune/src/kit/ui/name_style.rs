//! State the window keeps between frames for `view/name_style`.

/// What the window holds while it's open.
pub struct StyleDraft {
    pub start: (u8, u8, String),
    pub font: u8,
    pub effect: u8,
    /// The colours as written, joined by commas.
    pub key: String,
    /// The colour the code field is for.
    pub slot: usize,
    /// What the code field held at the last look.
    pub told: String,
}

impl StyleDraft {
    pub fn new(font: u8, effect: u8, key: String) -> Self {
        let effect = effect.max(1);
        let key = if key.is_empty() {
            presets(effect)[0].to_owned()
        } else {
            key
        };
        Self {
            start: (font, effect, key.clone()),
            font,
            effect,
            key,
            slot: 0,
            told: String::new(),
        }
    }

    pub fn changed(&self) -> bool {
        let (font, effect, key) = &self.start;
        self.font != *font || self.effect != *effect || self.key != *key
    }

    pub fn colours(&self) -> impl Iterator<Item = u32> + '_ {
        self.key.split(',').filter_map(parse)
    }

    pub fn colour(&self, slot: usize) -> u32 {
        self.colours().nth(slot).unwrap_or(0)
    }

    /// The code under the field.
    pub fn code(&self) -> String {
        format!("{:06x}", self.colour(self.slot))
    }

    /// One colour of one's own, the others as they were.
    pub fn paint(&mut self, slot: usize, rgb: u32) {
        let mut parts: Vec<String> = self.key.split(',').map(str::to_owned).collect();
        parts.resize(handles(self.effect).max(1), "000000".to_owned());
        parts[slot] = format!("{rgb:06x}");
        self.key = parts.join(",");
    }
}

pub fn presets(effect: u8) -> &'static [&'static str] {
    match effect {
        2 => &GRADIENT,
        3 => &NEON,
        4 => &TOON,
        5 => &POP,
        7 => &PRISM,
        8 => &GUMMY,
        _ => &SOLID,
    }
}

/// How many colours one's own style has: a gradient's two ends, a prism's
/// five, one for the rest; a gummy's can only be Discord's.
pub fn handles(effect: u8) -> usize {
    match effect {
        2 => 2,
        7 => 5,
        8 => 0,
        _ => 1,
    }
}

pub fn parse(code: &str) -> Option<u32> {
    let hex = code.trim().trim_start_matches('#');
    (hex.len() == 6)
        .then(|| u32::from_str_radix(hex, 16).ok())
        .flatten()
}

/// Each effect's presets, as Discord's window offers them.
pub const SOLID: [&str; 7] = [
    "f0f0f2", "26e36e", "1f99ec", "c32cfe", "da034a", "f93824", "c6a617",
];

pub const NEON: [&str; 7] = [
    "6b20ee", "26e36e", "1f99ec", "c32cfe", "da034a", "f93824", "c6a617",
];

pub const TOON: [&str; 7] = [
    "f52399", "26e36e", "1f99ec", "c32cfe", "da034a", "f93824", "c6a617",
];

pub const POP: [&str; 7] = [
    "12d088", "26e36e", "1f99ec", "c32cfe", "da034a", "f93824", "c6a617",
];

pub const GRADIENT: [&str; 5] = [
    "2dafa7,fec491",
    "ca63fa,417ae4",
    "7c61c4,6bba9f",
    "edaab1,e577da",
    "f39054,e764cf",
];

pub const GUMMY: [&str; 7] = [
    "eaaad6,aadef1,baa8ef,baebcc",
    "fe70c2,f550a8,fe9bd6,da6cb8",
    "ffb67c,ff9571,ff7e7a,f06c8b",
    "c4ed66,98de61,6dcd64,46bc67",
    "7db8fe,8fe0d0,9d95f5,67cff0",
    "d77cfe,b56cfe,e45de5,8c6dfe",
    "d83b60,c94ccb,8c5dfe,b06dfe",
];

pub const PRISM: [&str; 4] = [
    "fe9444,37ee80,fee048,ff4ed3,5966f2",
    "90c464,68e971,fed84f,fe63bd,b458e0",
    "7ed8ed,7dbbfe,828bfe,ad72fe,d17bed",
    "a5160f,d32f15,f45e18,fc8d05,feb122",
];
