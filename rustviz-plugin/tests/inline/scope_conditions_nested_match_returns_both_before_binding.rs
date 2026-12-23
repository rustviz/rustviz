fn tag_band(major: u8, minor: u8, s: String) -> String {
    let prefix = match major {
        1..=3 => match minor {
            0..=9 => "v1",
            _ => return String::from("bad-minor"),
        },
        _ => return String::from("bad-major"),
    };
    format!("{prefix}:{s}")
}
