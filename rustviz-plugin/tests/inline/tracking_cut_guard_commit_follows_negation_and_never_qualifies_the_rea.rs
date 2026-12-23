// Rust switches on is_empty, the operand of !. The false successor commits.
struct Guard(u8);
impl Drop for Guard {
    fn drop(&mut self) {}
}

fn make() -> (Guard, String) {
    (Guard(1), String::from("ok"))
}

fn take_early() -> String {
    match make() {
        (_, s) if !s.is_empty() => return s,
        _ => String::new(),
    }
}

fn main() {
    let _ = take_early();
}
