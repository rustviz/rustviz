// combo: panic_unwind + guard: panicking inside a match guard unwinds and drops the scrutinee as a whole because no pattern binding was moved yet
struct Guard(u8);
impl Drop for Guard {
    fn drop(&mut self) {}
}

fn check(boom: bool) -> bool {
    if boom {
        panic!("guard panic");
    }
    true
}

fn run(opt: Option<Guard>, boom: bool) -> u8 {
    match opt {
        Some(g) if { let _ = &opt; check(boom) } => g.0,
        _ => 0,
    }
}

fn main() {
    let _ = run(Some(Guard(1)), false);
}
