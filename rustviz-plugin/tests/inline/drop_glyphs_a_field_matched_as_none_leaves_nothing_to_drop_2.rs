fn f(a: (Option<String>, Option<String>)) -> usize {
    if let (Some(x), _) = a {
        x.len()
    } else {
        0
    }
}
