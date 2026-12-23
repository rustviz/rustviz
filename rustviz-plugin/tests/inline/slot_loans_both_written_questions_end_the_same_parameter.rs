fn run(a: bool, b: bool, x: Option<Vec<u8>>, y: Option<Vec<u8>>) -> Option<Vec<u8>> {
    let pair = (y?, x?);
    if !b {
        drop(pair.0);
    }
    Some(pair.1)
}
