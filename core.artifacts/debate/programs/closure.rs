pub fn call(n: u8) -> u8 {
    let f = || n;
    f()
}
