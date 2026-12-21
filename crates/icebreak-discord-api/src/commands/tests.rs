use super::*;
use serde_json::json;

fn owner(name: &str) -> Owner {
    Owner::Guild(name.into())
}

fn served(version: &str) -> Value {
    json!({"applications": [{"id": "7", "name": "Status Bot", "bot_id": "7"}],
           "application_commands": [], "version": version})
}

#[tokio::test]
async fn an_index_is_kept_until_discords_client_would_fetch_it_again() {
    let kept = Kept::default();
    let asked = std::cell::Cell::new(0);
    let mut fetch = |_: String| {
        asked.set(asked.get() + 1);
        async { Ok(Some(served("1"))) }
    };
    kept.get(owner("1"), None, &mut fetch).await.unwrap();
    kept.get(owner("1"), None, &mut fetch).await.unwrap();
    kept.get(Owner::Channel("5".into()), Some("7"), &mut fetch)
        .await
        .unwrap();
    assert_eq!(asked.get(), 2);
    kept.mark(&Stale::Guild {
        guild: "1".into(),
        version: Some("1".into()),
    });
    kept.get(owner("1"), None, &mut fetch).await.unwrap();
    assert_eq!(asked.get(), 2, "the version it has");
    kept.mark(&Stale::Guild {
        guild: "1".into(),
        version: Some("2".into()),
    });
    kept.get(owner("1"), None, &mut fetch).await.unwrap();
    kept.get(Owner::Channel("5".into()), Some("7"), &mut fetch)
        .await
        .unwrap();
    assert_eq!(asked.get(), 4, "a newer one, and the DM with its bot");
    kept.mark(&Stale::User);
    kept.get(owner("1"), None, &mut fetch).await.unwrap();
    assert_eq!(asked.get(), 4);
    kept.mark(&Stale::All);
    kept.get(owner("1"), None, &mut fetch).await.unwrap();
    assert_eq!(asked.get(), 5);
}

#[tokio::test]
async fn a_failed_index_waits_before_asking_again_and_the_oldest_goes_first() {
    let kept = Kept::default();
    let asked = std::cell::Cell::new(0);
    let mut failing = |_: String| {
        asked.set(asked.get() + 1);
        async { Err(anyhow!("refused")) }
    };
    assert!(kept.get(owner("1"), None, &mut failing).await.is_err());
    assert!(kept.get(owner("1"), None, &mut failing).await.is_err());
    assert_eq!(asked.get(), 1, "not again within {RETRY_AFTER:?}");
    let mut fetch = |_: String| async { Ok(Some(served("1"))) };
    let kept = Kept::default();
    for guild in 0..KEPT {
        kept.get(owner(&format!("g{guild}")), None, &mut fetch)
            .await
            .unwrap();
    }
    // The first used again, then one more: the second goes.
    kept.get(owner("g0"), None, &mut fetch).await.unwrap();
    kept.get(owner("new"), None, &mut fetch).await.unwrap();
    let slots = kept.slots();
    assert_eq!(slots.len(), KEPT);
    assert!(slots.iter().any(|slot| slot.owner == owner("g0")));
    assert!(!slots.iter().any(|slot| slot.owner == owner("g1")));
}
