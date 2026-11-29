fn run(take_short_path: bool) {
    let o = Some(String::from("hey"));
    if let Some(x5) = &o && x5.len() > 1 {
        if take_short_path {
        } else {
            let r4 = x5;
            let r5 = r4;
        }
    } else {
    }
}
