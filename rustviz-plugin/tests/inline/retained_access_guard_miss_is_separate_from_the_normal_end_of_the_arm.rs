fn run(a: bool, b: bool, slot: Option<Box<String>>) {
    match slot {
        Some(ref x) if !b => {
            let value = x; drop(value);
        }
        rest => drop(rest),
    }
}
