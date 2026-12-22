struct Counter {
    n: i32,
}
impl Counter {
    fn slot(&mut self) -> &mut i32 {
        &mut self.n
    }
}
fn main() {
    let mut c = Counter { n: 0 };
    let s = c.slot();
    *s += 1;
    println!("{}", c.n);
}
