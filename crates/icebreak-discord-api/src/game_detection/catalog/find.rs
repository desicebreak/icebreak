//! Finding games by name in the kept list, for a server's profile. Names
//! aren't kept in memory: a search reads them through, off the UI's and the
//! network's threads.

use super::*;

/// The part of a kept rule or Steam game a search reads.
#[derive(Deserialize)]
struct RuleName {
    #[serde(default)]
    game_id: Option<u64>,
    game_name: String,
}

/// How well a name answers a search, the best first: the name itself, its
/// start, a word's start, then anywhere in it.
fn rank(name: &str, query: &str) -> Option<u8> {
    let at = name.find(query)?;
    Some(if name.len() == query.len() {
        0
    } else if at == 0 {
        1
    } else if name.match_indices(query).any(|(at, _)| {
        name[..at]
            .chars()
            .next_back()
            .is_some_and(|before| !before.is_alphanumeric())
    }) {
        2
    } else {
        3
    })
}

impl GameStore {
    /// Up to `most` games whose name has `query`, by id, the best first.
    fn find(&self, query: &str, most: usize) -> Vec<(u64, String)> {
        let query = query.trim().to_lowercase();
        if query.is_empty() {
            return vec![];
        }
        let mut found: HashMap<u64, (u8, String)> = HashMap::new();
        let mut look = |id: Option<u64>, name: String| {
            if let Some(id) = id
                && let Some(rank) = rank(&name.to_lowercase(), &query)
            {
                found.entry(id).or_insert((rank, name));
            }
        };
        for entry in self.keyspace().prefix(PREFIX_RULE) {
            if let Ok(value) = entry.value()
                && let Ok(rules) = rmp_serde::from_slice::<Vec<RuleName>>(&value)
            {
                for rule in rules {
                    look(rule.game_id, rule.game_name);
                }
            }
        }
        for entry in self.keyspace().prefix(PREFIX_STEAM) {
            if let Ok(value) = entry.value()
                && let Ok(game) = rmp_serde::from_slice::<StoredGame>(&value)
            {
                look(game.id, game.name);
            }
        }
        let mut found: Vec<_> = found.into_iter().collect();
        found.sort_by(|(_, a), (_, b)| (a.0, a.1.len(), &a.1).cmp(&(b.0, b.1.len(), &b.1)));
        found.truncate(most);
        found
            .into_iter()
            .map(|(id, (_, name))| (id, name))
            .collect()
    }
}

/// Up to `most` games whose name has `query`, by id, the best first. The
/// list is fetched first if game detection hasn't kept one.
pub(in super::super) async fn find(
    api: &Api,
    target: StoreTarget,
    query: &str,
    most: usize,
) -> Result<Vec<(u64, String)>> {
    let search = |target: StoreTarget, query: String| {
        tokio::task::spawn_blocking(move || -> Result<_> {
            let store = GameStore::open(&target)?.context("no game catalogue")?;
            Ok(store
                .read_meta()
                .is_some()
                .then(|| store.find(&query, most)))
        })
    };
    if let Some(found) = search(target.clone(), query.to_owned()).await?? {
        return Ok(found);
    }
    refresh(api, Some(target.clone()), false).await?;
    Ok(search(target, query.to_owned()).await??.unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_search_puts_the_name_itself_and_its_start_first() {
        let folder = tempfile::tempdir().unwrap();
        let store = GameStore::open_standalone(&folder.path().join("games")).unwrap();
        let named = ["Farcraft", "Craft", "Craftopia", "My Craft", "Factorio"];
        let steam = named
            .iter()
            .enumerate()
            .map(|(at, name)| {
                let id = at as u64 + 1;
                let game = StoredGame {
                    id: Some(id),
                    name: (*name).into(),
                };
                (id, game)
            })
            .collect();
        // The same game again, by its program.
        let rule = StoredRule {
            suffix: "craft.exe".into(),
            windows: true,
            arguments: None,
            game_id: Some(2),
            game_name: "Craft".into(),
        };
        let meta = CatalogMeta {
            names: vec![],
            with_arguments: vec![],
            rules: 1,
            updated_secs: 0,
            etag: None,
        };
        store
            .replace_all(&meta, &HashMap::from([(9, vec![rule])]), &steam)
            .unwrap();
        let names = |query: &str, most| -> Vec<String> {
            let found = store.find(query, most);
            found.into_iter().map(|(_, name)| name).collect()
        };
        assert_eq!(
            names(" CRAFT", 9),
            ["Craft", "Craftopia", "My Craft", "Farcraft"]
        );
        assert_eq!(names("craft", 2).len(), 2);
        assert!(names("", 9).is_empty() && names("doom", 9).is_empty());
    }
}
