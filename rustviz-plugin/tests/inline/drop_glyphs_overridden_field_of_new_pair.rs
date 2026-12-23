struct Guard(u8);
impl Drop for Guard {
    fn drop(&mut self) {}
}

struct Pair {
    a: Guard,
    b: Guard,
}

fn make_pair() -> Pair {
    Pair { a: Guard(1), b: Guard(2) }
}

fn mark(_x: u8) {}

fn main() {
    let p = Pair { a: Guard(10), ..make_pair() };
    mark(1);
    let _ = (p.a.0, p.b.0);
}
