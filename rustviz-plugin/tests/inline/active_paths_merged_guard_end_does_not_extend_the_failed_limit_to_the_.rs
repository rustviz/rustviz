pub fn f(mut a: Option<String>, b: bool) {
    match a {
        Some(ref mut x) if {
            let ok = x.is_empty();
            ok && b
        } => {
            x.clear();
        }
        _ => (),
    }
}
