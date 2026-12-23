fn run(a: bool, b: bool, x: Option<Option<String>>, y: Option<Option<String>>) -> Option<Option<String>> {
    let pair = (x?, y?);
    if b || a {
        let mut slot = Some(pair.0); drop(slot.take());
    }
    Some(pair.1)
}
