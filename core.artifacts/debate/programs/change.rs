pub fn change(mut n: u8) -> u8 {
    let r = &n;
    let old = *r;
    n = 0;
    old
}
