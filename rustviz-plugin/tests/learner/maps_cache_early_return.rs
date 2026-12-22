use std::collections::HashMap;

struct Squares {
    known: HashMap<u64, u64>,
    misses: u32,
}

impl Squares {
    fn get(&mut self, n: u64) -> u64 {
        if let Some(&square) = self.known.get(&n) {
            return square;
        }
        let square = n * n;
        self.misses += 1;
        self.known.insert(n, square);
        square
    }
}

fn main() {
    let mut squares = Squares { known: HashMap::new(), misses: 0 };
    let total = squares.get(4) + squares.get(5) + squares.get(4);
    println!("{total} after {} misses", squares.misses);
}
