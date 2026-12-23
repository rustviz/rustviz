fn f(cond: bool, stop: bool, s: String) -> Option<usize> {
    if cond && (if stop { return None } else { s.len() > 1 }) {
        println!("yes {}", s);
    } else {
        println!("no {}", s);
    }
    Some(s.len())
}
