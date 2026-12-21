fn probe(c: bool, s: &mut i32) {
    let m = &mut *s;
    if c {
        let mut b = Bomb(*s); b = Bomb(0);
        loop {}
    }
    *m = 42;
}
struct Bomb(i32);
impl Drop for Bomb {
    fn drop(&mut self) { panic!("read {}", self.0); }
}
fn main() { probe(true, &mut 7); }
