use crate::tests::signed_out;

use super::settle;

// The Matrix build asks for a Matrix ID first, with no token field.
#[test]
#[cfg(not(feature = "matrix"))]
fn token_field_waits_for_use_a_token() {
    let mut runtime = signed_out();
    assert!(runtime.find("signin/use-token").is_some());
    assert!(runtime.find("signin/token").is_none());
    crate::tests::press(&mut runtime, "signin/use-token");
    settle(&mut runtime);
    assert!(runtime.find("signin/token").is_some());
}
