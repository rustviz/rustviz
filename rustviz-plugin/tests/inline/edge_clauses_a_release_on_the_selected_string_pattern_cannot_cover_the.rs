fn go(slot: Option<String>, gate: Option<bool>) -> Option<String> {
    match slot {
        Some(x) => { gate?; gate?; Some(x) },
        _ => None,
    }
}
