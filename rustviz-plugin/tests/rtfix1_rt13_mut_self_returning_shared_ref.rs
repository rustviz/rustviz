struct Cache {
    value: String,
    hits: usize,
}

impl Cache {
    fn get_and_count(&mut self) -> &str {
        self.hits += 1;
        &self.value
    }
}

fn main() {
    let mut cache = Cache {
        value: String::from("cached"),
        hits: 0,
    };
    let v = cache.get_and_count();
    println!("got: {}", v);
    println!("hits: {}", cache.hits);
}
