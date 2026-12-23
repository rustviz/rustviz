// A nested match with two possible releases on the same row.
fn pick_copy<T: Copy>(pair: (T, String), ok: bool) -> (T, String) {
    if !ok { pair } else { match pair {
        (x @ _, s) if ok && !s.is_empty() => (x, s),
        (x, s) => (x, s),
    } }
}
fn main() {
    let _ = pick_copy((9u32, String::from("ok")), true);
}
