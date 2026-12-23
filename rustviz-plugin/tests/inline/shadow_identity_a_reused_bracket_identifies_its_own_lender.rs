fn f(x: String, a: String, b: String, k: bool) {
    if k {
        let x = &a;
        x.len();
    } else {
        let x = &b;
        x.len();
    }
    drop(x);
}
