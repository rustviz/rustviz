// The wildcard discards its reference. The temporary lives to the closing brace.
struct Guard(u8);
impl Drop for Guard {
    fn drop(&mut self) {}
}

fn mark(_x: u8) {}

fn main() {
    let _ = &Guard(1);
    mark(1);
    let _keep = &Guard(2);
    mark(2);
}
