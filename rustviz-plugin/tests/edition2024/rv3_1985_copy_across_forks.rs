fn run(mut o: Option<String>, use_copy: bool) {
    let out;
    if let Some(x) = &o && x.len() > 1 {
        out = x;
    } else {
        return;
    }
    if use_copy {
        println!("{out}");
    }
    o.take();
}
