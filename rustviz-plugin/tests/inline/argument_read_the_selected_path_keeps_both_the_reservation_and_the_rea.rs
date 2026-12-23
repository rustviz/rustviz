fn f(mut v: Vec<usize>, c: bool) {
    if c {
        v.push(v.len());
    }
}
