pub fn check(m: Option<u32>, gate:bool) {
    if gate { return; } else if let Some(a) = m && let Some(b) = &m {
        println!("{a} {b}");
    }
}
