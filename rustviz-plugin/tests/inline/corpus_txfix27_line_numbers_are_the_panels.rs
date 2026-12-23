fn helper(x: &str) -> &str { x } // rustviz: hide

fn first_long(v: Vec<String>, o: Option<usize>) -> Option<usize> {
    let n = o?;
    for s in v {
        if s.len() > n {
            return Some(s.len());
        }
    }
    let r = helper("x");
    let t = r;
    println!("{}", t);
    None
}
