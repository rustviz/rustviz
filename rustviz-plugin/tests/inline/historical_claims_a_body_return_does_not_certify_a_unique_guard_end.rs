fn f(a: bool, b: bool, c: bool, v: Option<String>) {
    match v {
        Some(ref x) if a && b => {
            if c { return; }
            drop(x.len());
        }
        _ => {}
    }
}
