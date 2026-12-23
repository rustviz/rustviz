macro_rules! check {
    ($test:expr, $tail:expr) => {{
        'skip: { if $test { break 'skip; } $tail?; }
        $tail?;
    }}
}
fn get() -> Option<()> { Some(()) }
fn checked(test: bool, x: String) -> Option<()> {
    check!(test, get());
    drop(x);
    Some(())
}
