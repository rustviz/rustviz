pub fn amount(score: Option<u32>, ok: bool) -> u32 {
    match score {
        Some(n) if n > 90 => n / 2,
        Some(n) if ok => {
            let rate = n / 4;
            rate
        }
        Some(_) => 0,
        None => 1,
    }
}
