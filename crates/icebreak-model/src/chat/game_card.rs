/// What a game or an app shows of someone on their Discord board, its values
/// in words already.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GameCard {
    /// The address of the application's icon.
    pub icon: Option<String>,
    pub title: Option<String>,
    pub subtitles: Vec<String>,
    /// The address of the picture beside them.
    pub picture: Option<String>,
    pub under: GameCardUnder,
}

/// What's under a game card's head.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum GameCardUnder {
    #[default]
    Nothing,
    Stats(Vec<GameStat>),
    Progress {
        goal: GameItem,
        /// What there is of it, as `3/10` or `30%`.
        said: String,
        percent: u8,
    },
    Items(Vec<GameItem>),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GameStat {
    pub value: String,
    pub label: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GameItem {
    pub picture: Option<String>,
    pub name: String,
    pub words: Option<String>,
}

impl GameCard {
    /// The addresses of its pictures.
    pub fn pictures(&self) -> impl Iterator<Item = &str> {
        let items = match &self.under {
            GameCardUnder::Items(items) => items.as_slice(),
            GameCardUnder::Progress { goal, .. } => std::slice::from_ref(goal),
            _ => &[],
        };
        [&self.icon, &self.picture]
            .into_iter()
            .chain(items.iter().map(|item| &item.picture))
            .flatten()
            .map(String::as_str)
    }
}
