// The enclosing assertion can hide the whole expression, or just the
// failure message. The written operands have their own places inside it.
fn selected(a: String, b: String, c: String, d: String, e: String, flag: bool) {
    assert!(flag || !a.is_empty());
    assert!(flag && !b.is_empty());
    debug_assert!(flag || !c.is_empty());
    debug_assert!(flag && !d.is_empty());
    assert!(flag, "{}", e.len());
}

fn independent(a: String, b: String, c: String, d: String, e: String, flag: bool) {
    assert!(flag && { debug_assert!(!a.is_empty()); !b.is_empty() });
    debug_assert!(flag && { assert!(!c.is_empty()); !d.is_empty() });
    assert!(flag, "{}", if flag { e.len() } else { 0 });
}

fn arguments(a: String, b: String, c: String, d: String, e: String, n: Option<u8>, flag: bool) {
    assert_eq!(matches!(n, Some(0)), flag || !a.is_empty());
    assert!(matches!(n, Some(_)) || !b.is_empty(), "{}", c.len());
    assert_eq!(if flag { d.len() } else { e.len() }, 0);
}

fn nested(x: String, n: Option<u8>, flag: bool) {
    assert!(flag || { assert!(matches!(n, Some(_)) || if flag { x.is_empty() } else { false }); true });
}

fn split(x: String, n: Option<u8>, flag: bool) {
    assert!(flag ||
        {
            assert!(matches!(n, Some(_)) ||
                if flag {
                    x
                        .is_empty()
                } else { false });
            true
        });
}

// Three successful question marks in one assignment. The introductions
// read alike but come from three independent compiler decisions.
fn add(first: Option<u32>, second: Option<u32>) -> Option<u32> {
    let value = (
        first?
            .checked_add(second?)
    )?;
    Some(value)
}
