fn run(a: bool, b: bool, mut v: Vec<Vec<u8>>) {
    while let Some(x) = v.pop() {
        match &x { _ => {} }
        if a && b { break; }
        v.push(x); break;
    }
    drop(v);
}
