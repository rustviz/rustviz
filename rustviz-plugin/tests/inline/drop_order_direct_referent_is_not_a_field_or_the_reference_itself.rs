fn give(x: &mut String) -> &mut String { x }
fn replace(x: &mut String) {
    *give(x) = String::new();
}
