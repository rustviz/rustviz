struct Fibonacci {
    pair: (u64, u64),
}
impl Iterator for Fibonacci {
    type Item = u64;
    fn next(&mut self) -> Option<Self::Item> {
        let (a, b) = self.pair;
        self.pair = (b, a.checked_add(b)?);
        Some(a)
    }
}
fn main() {
    let fib = Fibonacci { pair: (0, 1) };
    let small: Vec<u64> = fib.take_while(|n| *n < 30).collect();
    let mut evens = Fibonacci { pair: (0, 1) };
    let mut found = None;
    while let Some(n) = evens.next() {
        if n > 10 && n % 2 == 0 {
            found = Some(n);
            break;
        }
    }
    println!("{small:?} {found:?} {}", evens.pair.0);
}
