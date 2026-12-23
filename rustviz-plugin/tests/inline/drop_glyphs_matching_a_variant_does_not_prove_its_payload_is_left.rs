pub fn f(t: Option<String>, b: bool) {
    match t {
        Some(x) if {
            drop(&x);
            b
        } => drop(x),
        _ => (),
    }
}
