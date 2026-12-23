struct Cache<F: Fn(u32) -> u32> {
    calculation: F,
    value: Option<u32>,
}

impl<F: Fn(u32) -> u32> Cache<F> {
    fn new(calculation: F) -> Cache<F> {
        Cache {
            calculation,
            value: None,
        }
    }

    fn get(&mut self, input: u32) -> u32 {
        match self.value {
            Some(value) => value,
            None => {
                let result = (self.calculation)(input);
                self.value = Some(result);
                result
            }
        }
    }
}

fn main() {
    let mut cache = Cache::new(|n| n * n);
    let first = cache.get(7);
    let second = cache.get(7);
    println!("{} and {}", first, second);
}
