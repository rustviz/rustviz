struct RecentCache {
    entries: Vec<(u32, String)>,
    limit: usize,
}

impl RecentCache {
    fn find(&self, id: u32) -> Option<&String> {
        for (key, value) in &self.entries {
            if *key == id {
                return Some(value);
            }
        }
        None
    }

    fn store(&mut self, id: u32, value: String) {
        if self.entries.len() == self.limit {
            let (old_id, _) = self.entries.remove(0);
            println!("Dropping entry {}", old_id);
        }
        self.entries.push((id, value));
    }
}

fn main() {
    let mut cache = RecentCache { entries: Vec::new(), limit: 2 };
    cache.store(1, String::from("one"));
    cache.store(2, String::from("two"));
    cache.store(3, String::from("three"));
    match cache.find(1) {
        Some(value) => println!("Found {}", value),
        None => println!("Entry 1 is gone"),
    }
}
