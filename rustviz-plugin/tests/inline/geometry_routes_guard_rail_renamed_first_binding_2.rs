pub fn f(mut a: String, b: bool) {
    match a {
        ref mut x if {
            let ok = x.is_empty();
            ok && b
        } => {
            x.clear();
        }
        _ => (),
    }
}
