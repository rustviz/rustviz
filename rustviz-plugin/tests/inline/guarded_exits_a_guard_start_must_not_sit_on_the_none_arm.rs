struct Guard(u8);
impl Drop for Guard {
    fn drop(&mut self) {}
}
fn check(boom: bool) -> bool {
    if boom { panic!() }
    true
}
fn run(opt: Option<Guard>, boom: bool) -> u8 {
    match opt {
        Some(g) if check(boom) => g.0,
        None => { let _ = &opt; 0 }, _ => 0,
    }
}
fn main() { let _ = run(Some(Guard(1)), false); }
