// The scrutinee has the same written end on success and on failure.
fn success(x: Result<String, String>) {
    if let Ok(s) = std::hint::black_box(x) {
        drop(s);
    }
}
fn failure(x: Result<String, String>) {
    if let Err(s) = std::hint::black_box(x) { drop(s); }
}
fn optional(x: Option<String>) {
    if let Some(s) = std::hint::black_box(x) { drop(s); }
}
fn either(x: Result<String, String>) {
    match std::hint::black_box(x) {
        Ok(s) => drop(s),
        Err(s) => drop(s),
    }
}
fn explicit(x: String, stop: bool) {
    if stop { return; }
    drop(x);
}
fn residual(a: Option<()>, b: Option<String>) -> Option<()> {
    a?; b?;
    Some(())
}
fn reserve(seats: &mut Vec<Vec<bool>>, i: usize) -> bool {
    let line = &mut seats[i];
    if line[i] { return false; }
    line[i] = true;
    true
}
fn main() {}
