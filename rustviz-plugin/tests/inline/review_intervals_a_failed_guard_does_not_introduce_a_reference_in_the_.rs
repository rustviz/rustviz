struct Guard(String);
impl Drop for Guard {
    fn drop(&mut self) {}
}
fn make() -> Guard {
    Guard(String::from("tmp"))
}
fn mark(_x: u8) {}

fn main() {
    let n = match make() {
        Guard(ref mut s) if !s.is_empty() => {
            s.push('!');
            mark(1);
            s.len()
        }
        _ => 0,
    };
    mark(2);
    let _ = n;
}
