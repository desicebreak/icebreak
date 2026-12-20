use super::*;

#[test]
fn the_first_plugin_to_ask_wins_and_hidden_servers_add_up() {
    let mut prefs = Prefs::default();
    assert!(prefs.set(
        0,
        Pref::Picker(Some(PickerOptions {
            gif_insert: Some(true),
            hide_servers: vec!["a".into()],
            ..PickerOptions::default()
        }))
    ));
    assert!(prefs.set(
        1,
        Pref::Picker(Some(PickerOptions {
            gif_insert: Some(false),
            sticker_insert: Some(true),
            hide_servers: vec!["b".into(), "a".into()],
            ..PickerOptions::default()
        }))
    ));
    let options = prefs.picker(&[]);
    assert_eq!(options.gif_insert, Some(true));
    assert_eq!(options.sticker_insert, Some(true));
    assert_eq!(options.hide_servers, ["a", "b"]);
    assert_eq!(prefs.picker(&[0]).gif_insert, Some(false), "one off here");
    assert!(prefs.set(
        0,
        Pref::Suggestions(vec![Suggestion {
            name: "shrug".into(),
            insert: "¯\\_(ツ)_/¯".into(),
            detail: String::new(),
        }])
    ));
    assert_eq!(prefs.suggestions(&[]).count(), 1);
    assert!(prefs.set(0, Pref::Picker(None)));
    assert!(prefs.forget(0));
    assert!(!prefs.forget(0));
    assert_eq!(prefs.picker(&[]).gif_insert, Some(false));
}
