//! Code in a message with Extra formatting on and off: the frame, its Copy
//! and fold, and what a fence with no language is called.

use std::sync::Arc;

use super::{press, preview};
use crate::window::Window;

/// Puts `body` in the preview's last message and builds it; its item.
fn say(runtime: &mut rune::Runtime<Window>, body: &str) -> String {
    let messages = Arc::make_mut(&mut runtime.state.client.app.state.messages);
    let message = Arc::make_mut(messages.last_mut().expect("preview has messages"));
    message.formatted = true;
    message.body = body.into();
    let item = message.item.clone();
    settle(runtime);
    item
}

fn settle(runtime: &mut rune::Runtime<Window>) {
    runtime.invalidate();
    for _ in 0..6 {
        runtime.frame(1.0 / 60.0);
    }
}

fn shows(runtime: &rune::Runtime<Window>, words: &str) -> bool {
    runtime
        .elements()
        .iter()
        .any(|e| e.text.as_deref() == Some(words) && !e.exiting)
}

#[test]
fn a_fence_shows_its_language_and_a_copy_button() {
    let mut runtime = preview();
    let item = say(&mut runtime, "```rust\nfn main() {}\n```");
    assert!(shows(&runtime, "rust"));
    assert!(shows(&runtime, "Copy"));
    let key = runtime
        .elements()
        .iter()
        .find_map(|e| {
            e.key
                .clone()
                .filter(|k| k.starts_with(&item) && k.ends_with("/copy"))
        })
        .expect("a Copy button keyed under the message");
    press(&mut runtime, &key);
    assert!(
        shows(&runtime, "Copied"),
        "the button says so once it has copied"
    );
}

#[test]
fn a_fence_with_no_language_is_labelled_a_guess_only_when_sure() {
    let mut runtime = preview();
    say(&mut runtime, "```\n{\"a\": [1, 2]}\n```");
    assert!(shows(&runtime, "json (guessed)"));
    say(&mut runtime, "```\njust some words\n```");
    assert!(!shows(&runtime, "json (guessed)"));
    assert!(shows(&runtime, "Copy"));
}

#[test]
fn extra_formatting_off_is_discords_plain_block() {
    let mut runtime = preview();
    runtime.state.prefs.put("extra_formatting", &false);
    say(&mut runtime, "```rust\nfn main() {}\n```");
    assert!(!shows(&runtime, "Copy"));
    assert!(!shows(&runtime, "rust"));
    assert!(shows(&runtime, "fn main() {}"));
}

#[test]
fn a_long_block_folds_with_collapse_long_and_numbers_come_on_asking() {
    let mut runtime = preview();
    runtime.state.prefs.put("collapse_long", &true);
    let code = (1..=40)
        .map(|n| format!("let v{n} = {n};"))
        .collect::<Vec<_>>()
        .join("\n");
    let item = say(&mut runtime, &format!("```js\n{code}\n```"));
    assert!(shows(&runtime, "Show more"));
    assert!(!shows(&runtime, "Show less"));
    let key = format!("{item}/code/6/fold");
    press(&mut runtime, &key);
    settle(&mut runtime);
    assert!(shows(&runtime, "Show less"));

    runtime.state.prefs.put("code_line_numbers", &true);
    settle(&mut runtime);
    assert!(runtime.elements().iter().any(|e| {
        e.text
            .as_deref()
            .is_some_and(|t| t.starts_with(" 1\n 2\n 3") || t.starts_with("1\n2\n3"))
    }));
}

#[test]
fn double_dollars_make_a_formula_and_a_single_dollar_stays_text() {
    let mut runtime = preview();
    say(&mut runtime, "costs $5 and $6");
    assert!(shows(&runtime, "costs $5 and $6"));
    say(&mut runtime, "so $$x^2$$ holds");
    assert!(shows(&runtime, "so"));
    assert!(!shows(&runtime, "so $$x^2$$ holds"));
    assert!(shows(&runtime, "holds"));
}
