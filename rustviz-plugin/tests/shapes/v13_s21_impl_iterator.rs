// shape: traits: a hand-written Iterator impl driven by a for loop.
// Found by ver13 (probes/shapes/s21_impl_iterator.rs).
struct Counter {
    n: u32,
}

impl Iterator for Counter {
    type Item = u32;
    fn next(&mut self) -> Option<u32> {
        if self.n < 3 {
            self.n += 1;
            Some(self.n)
        } else {
            None
        }
    }
}

fn main() {
    let mut c = Counter { n: 0 };
    let first = c.next();
    let rest: Vec<u32> = c.collect();
    println!("{:?} {:?}", first, rest);
}
