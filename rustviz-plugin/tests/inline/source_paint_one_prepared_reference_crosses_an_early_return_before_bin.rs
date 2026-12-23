fn choose(item: Option<&'static str>)->Option<&'static str> {
    let text = match item {
        Some(a) => a,
        None => return None,
    };
    Some(text)
}
