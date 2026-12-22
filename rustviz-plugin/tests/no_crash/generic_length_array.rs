// Whether [T; N] needs dropping is asked with N unknown.
fn keep<const N: usize>(names: [String; N]) -> usize {
    let kept = names;
    let maybe = Some(kept);
    maybe.map_or(0, |all| all.len())
}
