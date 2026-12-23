pub fn check(m: Option<u32>, gate:Option<i32>) {
    if let Some(a) = m && let Some(b) = gate && let Some(c) = &m {
        println!("{a} {b} {c}");
    }
}
