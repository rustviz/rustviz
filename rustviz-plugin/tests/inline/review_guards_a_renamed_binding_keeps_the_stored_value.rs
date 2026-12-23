pub fn f(mut a: String, b: bool) {
    match a {
        mut x if {
            let ok = x.is_empty();
            ok && b
        } => {
            x.clear();
        }
        _ => drop(a),
    }
}
