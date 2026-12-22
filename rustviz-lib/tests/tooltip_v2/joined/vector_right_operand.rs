fn run(a: bool, b: bool, x: Option<Vec<u8>>, y: Option<Vec<u8>>) -> Option<Vec<u8>> {
    let l = x?;
    let pair = (l, y?);
    if b || a {
        let _value = pair.0;
    }
    Some(pair.1)
}
