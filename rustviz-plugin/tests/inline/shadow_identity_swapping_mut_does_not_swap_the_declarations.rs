fn f(x: String, c: bool) {
    let x = if c { /* β */ let x = &x;
        x.len()
    } else {
        drop(x);
        0
    };
    let n = x + 1;
}
