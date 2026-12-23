// Both drops follow the call which produces the input to ?.
struct Guard(u8);
impl Drop for Guard {
    fn drop(&mut self) {}
}

impl Guard {
    fn check(&self) -> Option<u8> {
        if self.0 > 0 { Some(self.0) } else { None }
    }
}

fn run() -> Option<u8> {
    let n = Guard(1).check()?;
    Some(n + 1)
}

fn main() {
    let _ = run();
}
