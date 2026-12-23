fn run(v: Vec<String>, o: Option<String>, m: &String) -> Option<usize> {
    if let Some(x) = v.first() && m.len() > 2 {
        let Some(x2) = v.first() else { return None; };
    }
    let Some(x3) = o else { return None; };
    Some(x3.len())
}
