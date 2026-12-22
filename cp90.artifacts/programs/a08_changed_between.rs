fn f(mut n: u32, s: String) {
    if n > 10 {
        return;
    }
    n += 5;
    if n > 2 {
        drop(s);
    }
}
