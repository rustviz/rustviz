fn f(mut n: u32, s: String) -> String {
    let r = loop {
        n += 1;
        if n == 3 {
            break s;
        }
    };
    r
}
