struct Cache {
    value: Option<String>,
    misses: u32,
}
impl Cache {
    fn get(&mut self) -> &String {
        if self.value.is_none() {
            self.misses += 1;
        }
        self.value.get_or_insert_with(|| String::from("computed"))
    }
}
fn main() {
    let mut cache = Cache { value: None, misses: 0 };
    let v = cache.get();
    println!("{v}");
    let n = cache.get().len();
    println!("{n} {}", cache.misses);
}
