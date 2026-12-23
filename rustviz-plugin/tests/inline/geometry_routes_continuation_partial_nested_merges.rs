struct Pair {
    a: String,
    b: String,
}

fn else_if(p: Pair, c: bool, d: bool) {
    let s2 = p.b;
    if c {
        drop(p.a);
    } else if d {
        drop(p.a);
    }
}
