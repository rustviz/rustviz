pub fn f(mut s: String, b: bool) {
    let r = &mut s;
    match r {
        x if {
            let ok = x.is_empty();
            ok && b
        } => {
            x.clear();
        }
        _ => (),
    }
}
