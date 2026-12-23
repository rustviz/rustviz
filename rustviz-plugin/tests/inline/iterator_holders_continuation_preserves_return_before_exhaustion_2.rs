fn f(mut v: Vec<String>) {
    while let Some(x) = v.pop() {
        if x.is_empty() { return; }
    }
    let n = 1;
    drop(n);
}
