//! Checks the TypeScript a plugin is written against.

/// `plugin-kit/icebreak.d.ts` is what a plugin's author, or the model writing
/// it, is told exists: a name missing there reads as a type error.
#[test]
fn the_type_declarations_name_every_method_event_and_hook() {
    let declared = include_str!("../../../plugin-kit/icebreak.d.ts");
    let events = crate::event::EventKind::ALL.map(|kind| kind.as_str());
    let hooks = crate::hook::HookKind::ALL.map(|kind| kind.as_str());
    let names = crate::call::method::ALL.iter().chain(&events).chain(&hooks);
    for name in names {
        assert!(
            declared.contains(&format!("\"{name}\"")),
            "plugin-kit/icebreak.d.ts doesn't name `{name}`"
        );
    }
}
