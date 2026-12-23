// combo: generics_copy + at_bind + guard: a tuple pattern (x @ _, y) with a guard copies x if T: Copy but moves x only on guard success if unconstrained
fn pick_copy<T: Copy>(pair: (T, String), ok: bool) -> (T, String) {
    match pair {
        (x @ _, s) if ok && !s.is_empty() => (x, s),
        ref other => other.clone(),
    }
}

fn main() {
    let _ = pick_copy((9u32, String::from("ok")), true);
}
