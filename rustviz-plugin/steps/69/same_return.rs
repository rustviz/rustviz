fn together(a: String) {
    let p = &a; let q = &a;
    println!("{q} {p:?}");
}

fn copies(c: bool, a: String) {
    let p = &a; let q = &a;
    let r = p;
    if c {
        eprintln!("{p} {q} {r} {p}");
    } else {
        println!("{1} {0} {1} {2}", q, p, p);
    }
}

fn changed(c: bool, a: String, b: String) {
    let mut p = &a;
    let q = &a;
    if c { p = &b; }
    println!("{p} {q}");
}

fn new_name(a: String) {
    let text = &a;
    let r#type = &a;
    let text = &a;
    let message = format!("{text} {type}");
}
