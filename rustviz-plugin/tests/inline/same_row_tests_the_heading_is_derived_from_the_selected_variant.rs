pub fn check(gate: Result<i32, bool>, slot: Result<String, ()>) {
    if let Ok(t) = gate && let Ok(x) = &slot {
        println!("{t} {x}");
    }
}
