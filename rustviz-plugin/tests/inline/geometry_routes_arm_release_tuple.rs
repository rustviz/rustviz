fn f(mut s: Option<(String, String)>) {
    match &mut s {
        Some((x, y)) => {
            x.clear();
            y.clear();
        }
        None => (),
    }
}
