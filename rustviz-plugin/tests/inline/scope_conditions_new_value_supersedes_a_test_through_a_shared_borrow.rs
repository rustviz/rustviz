fn held(o: Option<String>) -> usize {
    let None = &o else { return o.as_ref().unwrap().len(); };
    0
}
