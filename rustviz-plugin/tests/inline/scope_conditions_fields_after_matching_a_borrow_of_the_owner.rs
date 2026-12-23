fn held(o: Option<String>) -> usize {
    let Some(s) = &o else { return 0; };
    s.len()
}
