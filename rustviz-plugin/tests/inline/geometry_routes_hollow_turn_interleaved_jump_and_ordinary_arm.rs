fn run(a: bool, b: bool, mut v: Vec<Vec<u8>>) {
    while let Some(x) = v.pop() {
        drop(&x);
        if a && b { break; }
        drop(x);
    }
    drop(v);
}
