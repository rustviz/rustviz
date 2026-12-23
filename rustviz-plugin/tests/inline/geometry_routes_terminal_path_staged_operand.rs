fn run(a: bool, b: bool, x: Option<String>, y: Option<String>) -> Option<String> {
    let l = x?;
    let pair = (l, y?);
    if b || a {
        drop(pair.0);
    }
    Some(pair.1)
}
