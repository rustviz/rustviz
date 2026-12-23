pub fn f(v: Vec<String>, s: String) {
    for t in v {
        if t.is_empty() {
            drop(s);
            break;
        }
        drop(t);
    }
    let n = 1;
}
