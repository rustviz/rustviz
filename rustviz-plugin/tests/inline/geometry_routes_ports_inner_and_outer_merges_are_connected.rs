fn f(s: String, o: Option<String>, a: bool, b: bool, c: bool, d: bool) {
    if a {
        let _r = &s;
    } else if b {
        if c {
            println!("x");
        } else if d {
            let _w = s;
        } else {
            println!("z");
        }
        if let Some(x) = &o { } else { let _z = o.as_ref(); }
    } else {
        if let Some(x) = o { println!("{x}"); }
    }
    let _i = 1;
}
