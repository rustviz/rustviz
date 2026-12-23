fn f(x: String, a: String, b: String, k: bool) {
    if k {
        let mut x = a;
        x.push('c');
        drop(x);
    } else {
        let x = b;
        drop(x);
    }
    drop(x);
}
