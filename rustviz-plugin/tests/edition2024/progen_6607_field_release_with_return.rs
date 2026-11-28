struct Holder<'a> {
    r: &'a String,
}

fn run(s: String, t: String, a: bool, b: bool) {
    let mut h = Holder { r: &s };
    if a {
        h.r = &t;
        println!("{}", h.r);
    } else if b {
        println!("{}", h.r);
        return;
    } else {
        println!("{}", h.r);
    }
}
