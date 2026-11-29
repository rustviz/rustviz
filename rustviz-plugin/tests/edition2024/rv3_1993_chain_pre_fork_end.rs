fn run() -> Option<usize> {
    let o = Some(String::from("hi"));
    let r = o.as_ref().unwrap();
    if r.is_empty() && let Some(x3) = &o && x3.len() > 1 {
    } else {
    }
    Some(0)
}
