#[test]
fn testkit_placeholder_is_available() {
    let name = env!("CARGO_PKG_NAME");
    assert_eq!(name, "dupdit-testkit");
}
