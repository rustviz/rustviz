fn f(a: Vec<String>, b: Vec<String>) {
    for v in a {
        let v = v.len();
        drop(v);
    }
    for mut v in b {
        v.clear();
        let v = &v;
        let n = v.len();
    }
}
