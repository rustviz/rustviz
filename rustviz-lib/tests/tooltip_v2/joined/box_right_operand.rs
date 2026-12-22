fn run(a: bool, b: bool, x: Option<Box<String>>, y: Option<Box<String>>) -> Option<Box<String>> {
    let l = x?;
    let pair = (l, y?);
    if b || a {
        let _value = pair.0;
    }
    Some(pair.1)
}
