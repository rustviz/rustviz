fn take_digit(code: u8, opt: Option<String>) -> usize {
    if let 1..=9 = code && let Some(s) = opt {
        s.len()
    } else {
        0
    }
}
