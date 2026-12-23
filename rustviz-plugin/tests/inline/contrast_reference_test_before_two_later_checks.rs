fn run(o: Option<String>, flag: bool) -> Option<usize> {
    if let Some(x) = &o && x.len() > 1 && flag {
        let Some(x2) = o else { return None; };
    } else {
        println!("no");
    }
    Some(0)
}
