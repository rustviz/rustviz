pub fn discount(score: Option<u16>) -> u16 {
    match score {
        Some(n) if n > 80 => n / 2,
        Some(n) if n > 40 => {
            let rate = n / 4;
            rate
        }
        Some(_) => 0,
        None => 1,
    }
}
