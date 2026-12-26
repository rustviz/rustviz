fn change(mut o: Option<String>) {
    if o.is_some() {
        o = None;
    }
    drop(o);
}

fn capture(s: String, t: String) {
    let join = || s + t.as_str();
    drop(join());
}
