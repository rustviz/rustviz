use std::collections::HashMap;

struct Cache {
    values: HashMap<u32, u32>,
    hits: u32,
}

impl Cache {
    fn square(&mut self, n: u32) -> u32 {
        if let Some(value) = self.values.get(&n) {
            self.hits += 1;
            return *value;
        }
        let value = n * n;
        self.values.insert(n, value);
        value
    }
    fn fib(&mut self, n: u32) -> u64 {
        if n < 2 {
            return n as u64;
        }
        self.fib(n - 1) + self.fib(n - 2)
    }
}

fn main() {
    let mut cache = Cache { values: HashMap::new(), hits: 0 };
    println!("{} {} {}", cache.square(4), cache.square(4), cache.fib(5));
}
