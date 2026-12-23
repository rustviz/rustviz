fn run(a: bool, b: bool, slot: Option<Result<String,String>>) {
    match slot {
        Some(mut x) if a && b => {
            let mut slot = Some(x); drop(slot.take());
        }
        rest => drop(rest),
    }
}
