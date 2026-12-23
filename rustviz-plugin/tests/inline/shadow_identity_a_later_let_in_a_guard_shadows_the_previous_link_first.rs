fn f(x: u32, a: Option<String>, b: Option<u8>, c: Option<i32>) {
    match a {
        Some(x) if let Some(x) = b
            && x > 0
            && let Some(x) = c => drop(x),
        _ => drop(x),
    }
}
