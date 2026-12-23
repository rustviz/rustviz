fn go(slot: Option<(u8,String)>, gate: Option<bool>) -> Option<(u8,String)> {
    match slot {
        Some((x,y)) => { gate?; Some((x,y)) },
        _ => None,
    }
}
