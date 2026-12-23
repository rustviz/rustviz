fn f(cond: bool, opt: Option<usize>, s: String) -> Option<usize> {
    if cond && opt? > 0 {
        println!("yes {}", s);
    } else {
        println!("no {}", s);
    }
    Some(s.len())
}
