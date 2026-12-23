pub fn check(y: Option<u32>) {
    if let Some(n) = y && let Some(r) = &y {
        println!("{n}: {r}");
    }
}
