fn held(o: Option<String>, p: Option<String>, which: bool) -> usize {
    let chosen = if which { &o } else { &p };
    let Some(s) = chosen else { return 0; };
    s.len()
}
