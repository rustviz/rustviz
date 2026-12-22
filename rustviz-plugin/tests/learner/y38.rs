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
    let on = c.n == 0;
    let s = if on { Some(c.slot()) } else { None };
    println!("waiting");
    if let Some(n) = s {
        *n += 1;
    }
    println!("{}", c.n);
}
