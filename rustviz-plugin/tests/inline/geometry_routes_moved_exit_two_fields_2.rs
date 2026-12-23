fn go(slot: Option<(String,String)>, gate: Option<bool>) -> Option<(String,String)> {
    match slot {
        Some((x,y)) => { gate?; Some((x,y)) },
        _ => None,
    }
}
