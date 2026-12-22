fn f(n: u32, s: String) {
    if n > 10 {
        return;
    }
    let n = n + 20;
    if n > 15 {
        drop(s);
    }
}
