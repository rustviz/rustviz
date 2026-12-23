fn run(a: bool, b: bool, x: Option<Box<String>>, y: Option<Box<String>>) -> Option<Box<String>> {
    let l = x?;
    let pair = (l, y?);
    if a {
        let mut slot = Some(pair.0); drop(slot.take());
    }
    Some(pair.1)
}
