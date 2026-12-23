pub fn join(c: bool, mut s: String, t: String) -> String {
    if c {
        drop(s);
    }
    #[cfg(not(skip))]
    { s = t; }
    s
}
