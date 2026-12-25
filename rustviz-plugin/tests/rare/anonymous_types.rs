#[repr(i16)]
enum Direction {
    Forward = 1,
    Backward = -1,
}
struct Samples([u8; 2 + 1]);
fn main() {
    let a = Samples([4, 5, 6]);
    let s = &a.0;
    let n = s[Direction::Forward as usize];
    let _ = (n, Direction::Backward);
}
