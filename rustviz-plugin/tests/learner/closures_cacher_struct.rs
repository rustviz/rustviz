struct Cacher<T: Fn(u32) -> u32> {
    calculation: T,
    value: Option<u32>,
}
impl<T: Fn(u32) -> u32> Cacher<T> {
    fn value(&mut self, arg: u32) -> u32 {
        match self.value {
            Some(v) => v,
            None => {
                let v = (self.calculation)(arg);
                self.value = Some(v);
                v
            }
        }
    }
}

fn main() {
    let offset = 10;
    let mut cache = Cacher { calculation: |n| n + offset, value: None };
    let first = cache.value(1);
    let second = cache.value(2);
    println!("{first} {second}");
}
