fn next() -> Option<String> { None }

fn two(s: String) -> Option<Vec<String>> {
    let v = vec![s, next()?];
    Some(v)
}

fn pair(s: String) -> Option<String> {
    let (a, _b) = (s, next()?);
    Some(a)
}
