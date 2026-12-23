use std::collections::HashMap;

fn cached<F>(cache: &mut HashMap<u64, u64>, key: u64, compute: F) -> u64
where
    F: Fn(u64) -> u64,
{
    if let Some(value) = cache.get(&key) {
        println!("found {} in the cache", key);
        return *value;
    }
    let value = compute(key);
    cache.insert(key, value);
    value
}

fn main() {
    let mut cache = HashMap::new();
    let factor = 3;
    let triple = |n| n * factor;
    for key in [5, 8, 5] {
        let result = cached(&mut cache, key, triple);
        println!("{} -> {}", key, result);
    }
    println!("{} values cached", cache.len());
}
