fn held(mut o: Option<String>) -> usize {
    let Some(s) = &o else {
        o = Some(String::new());
        return o.as_ref().unwrap().len();
    };
    s.len()
}
