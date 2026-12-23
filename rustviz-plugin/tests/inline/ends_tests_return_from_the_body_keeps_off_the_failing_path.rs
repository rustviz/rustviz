fn f(a: Option<String>, c: bool, n: u32) -> usize {
    if let Some(x) = a && c {
        if n == 5 {
            return 0;
        }
        x.len()
    } else {
        2
    }
}
