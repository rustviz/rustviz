fn run(a: bool, b: bool, slot: Option<Vec<u8>>) {
    match slot {
        Some(ref x) if !b => {
            let mut slot = Some(x); drop(slot.take());
        }
        rest => drop(rest),
    }
}
