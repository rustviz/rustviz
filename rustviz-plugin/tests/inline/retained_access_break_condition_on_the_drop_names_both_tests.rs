fn run(a: bool, b: bool, mut v: Vec<Option<String>>) {
    while let Some(x) = v.pop() {
        let seen = &x; let _ = seen;
        if a && b { break; }
        v.push(x); break;
    }
    drop(v);
}
