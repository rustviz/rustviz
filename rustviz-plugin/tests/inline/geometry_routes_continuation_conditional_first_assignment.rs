fn three_arms(c: bool, k: u8) {
    let mut x;
    if c {
        x = String::new();
    }
    match k {
        0 => x = String::new(),
        1 => {
            x = String::new();
            drop(x);
        }
        _ => {}
    }
}
