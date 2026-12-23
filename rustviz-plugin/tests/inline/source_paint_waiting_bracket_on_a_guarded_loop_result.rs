fn collect_long(items: Vec<Option<&'static str>>) -> Vec<&'static str> {
    let mut out = Vec::new();
    for item in items {
        let s = match item {
            Some(s) if s.len() < 3 => return out,
            Some(s) if s.len() > 4 => s,
            Some(_) => return out,
            None => return out,
        };
        out.push(s);
    }
    out
}
