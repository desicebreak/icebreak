use super::*;

#[test]
fn subcommands_nest_in_their_group() {
    assert_eq!(
        nest(
            &["a".into(), "b".into()],
            vec![json!({"type": 3, "name": "x", "value": "y"})]
        ),
        json!([{"type": 2, "name": "a", "options": [
            {"type": 1, "name": "b", "options": [{"type": 3, "name": "x", "value": "y"}]}
        ]}])
    );
    assert_eq!(nest(&[], vec![]), json!([]));
}
