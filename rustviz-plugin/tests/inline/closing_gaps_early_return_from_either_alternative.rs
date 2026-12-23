fn size(pair: (Option<String>,Option<String>))->Option<usize> {
    match pair {
        (Some(s),None) | (None,Some(s)) => {
            let n=s.parse::<usize>().ok()?;
            Some(n)
        }
        _ => None,
    }
}
