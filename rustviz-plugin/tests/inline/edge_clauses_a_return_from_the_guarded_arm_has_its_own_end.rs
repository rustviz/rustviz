fn check(left: bool, right: bool, other: bool, value: Option<String>) {
    match value {
        Some(ref x) if left || right => {
            if other { return; } std::hint::black_box(x);
        }
        rest => drop(rest),
    }
}
fn test(x: bool)->bool {x}
