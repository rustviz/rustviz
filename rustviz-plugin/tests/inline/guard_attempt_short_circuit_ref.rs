fn run(a: bool, b: bool, slot: Option<Result<String,String>>) {
    match slot {
        Some(ref x) if a && b => {
            std::hint::black_box(x);
        }
        rest => drop(rest),
    }
}
