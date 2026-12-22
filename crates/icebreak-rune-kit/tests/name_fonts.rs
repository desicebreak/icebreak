//! A display name font is registered only once a name in it is on screen.
//! A test binary of its own, as registration is once per process.

use icebreak_rune_kit::{
    fonts::{self, name_family, name_text},
    look::type_,
};
use rune::{App, AppSpec, Cx, El, Env, Family, col, el};

const SIZE: (f32, f32) = (200.0, 100.0);

/// A name at the top of the window and another far below it.
fn view(_: &(), _: &mut Cx<()>) -> El {
    col()
        .child(name_text(3, "Ann", type_::NAME))
        .child(el().min_h(1000.0))
        .child(name_text(4, "Bea", type_::NAME))
}

#[test]
fn only_the_fonts_of_names_on_screen_are_registered() {
    let mut spec = AppSpec::new("Names", SIZE, || (), view);
    spec.fonts = fonts::STARTUP;
    spec.families = (fonts::SANS, "ui-monospace");
    let mut runtime = App::new(spec).headless_runtime(SIZE, Env::default());
    assert_eq!(name_family(3), Family::Sans, "not before it's drawn");
    for _ in 0..3 {
        runtime.frame(1.0 / 60.0);
    }
    assert_ne!(name_family(3), Family::Sans, "the name on screen");
    assert_eq!(name_family(4), Family::Sans, "not the one below");
    assert_eq!(name_family(11), Family::Sans, "the default is DM Sans");
}
