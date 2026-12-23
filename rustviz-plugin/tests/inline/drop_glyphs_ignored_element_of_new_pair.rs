struct Guard(u8);
impl Drop for Guard {
    fn drop(&mut self) {}
}

fn mark(_x: u8) {}

fn main() {
    let mut x = Guard(0);
    (_, x) = (Guard(1), Guard(2));
    mark(1);
    drop(x);
}
