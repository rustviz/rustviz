use std::collections::HashMap;

fn lookup(cache: &mut HashMap<u32, String>, id: u32) -> &String {
    if !cache.contains_key(&id) {
        let page = format!("page {id}");
        cache.insert(id, page);
    }
    &cache[&id]
}

fn main() {
    let mut cache = HashMap::new();
    let first = lookup(&mut cache, 1);
    println!("{first}");
    let size = lookup(&mut cache, 2).len();
    println!("{size} {}", cache.len());
}
