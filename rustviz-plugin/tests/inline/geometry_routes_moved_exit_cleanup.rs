fn go(slot: Option<String>, gate: Option<bool>) -> Option<String> {
    match slot {
        Some(x) => { loop { gate?; break Some(x) } },
        _ => None,
    }
}
