pub fn f(mut a: Option<&mut String>, b: bool) {
    match a {
        Some(x) if {
            let ok = x.is_empty();
            ok && b
        } => {
            x.clear();
        }
        _ => (),
    }
}
