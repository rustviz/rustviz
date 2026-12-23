pub fn f(o: Option<String>) -> usize {
    let temp = o;
    match temp {
        Some(s) => s.len(),
        None => 0,
    }
}
