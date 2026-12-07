// shape: long: a 150-line Book-style program (several fns, enums, loops).
// Found by ver13 (probes/shapes/s39_big150.rs); class CR02.
use std::collections::HashMap;

#[derive(Debug, Clone)]
struct Item {
    name: String,
    price: u32,
    tags: Vec<String>,
}

#[derive(Debug)]
enum Event {
    Added(Item),
    Removed(String),
    Discount { name: String, pct: u32 },
}

struct Store {
    items: Vec<Item>,
    log: Vec<String>,
}

impl Store {
    fn new() -> Store {
        Store { items: Vec::new(), log: Vec::new() }
    }

    fn add(&mut self, item: Item) {
        self.log.push(format!("add {}", item.name));
        self.items.push(item);
    }

    fn remove(&mut self, name: &str) -> Option<Item> {
        let pos = self.items.iter().position(|i| i.name == name)?;
        let removed = self.items.remove(pos);
        self.log.push(format!("remove {}", removed.name));
        Some(removed)
    }

    fn cheapest(&self) -> Option<&Item> {
        let mut best: Option<&Item> = None;
        for item in &self.items {
            match best {
                Some(b) if b.price <= item.price => {}
                _ => best = Some(item),
            }
        }
        best
    }

    fn discount(&mut self, name: &str, pct: u32) -> bool {
        for item in self.items.iter_mut() {
            if item.name == name {
                item.price = item.price * (100 - pct) / 100;
                return true;
            }
        }
        false
    }
}

fn make_item(name: &str, price: u32) -> Item {
    let tags = vec![String::from("new")];
    Item { name: name.to_string(), price, tags }
}

fn apply(store: &mut Store, ev: Event) -> String {
    match ev {
        Event::Added(item) => {
            let name = item.name.clone();
            store.add(item);
            name
        }
        Event::Removed(name) => match store.remove(&name) {
            Some(old) => old.name,
            None => String::from("missing"),
        },
        Event::Discount { name, pct } => {
            if store.discount(&name, pct) {
                name
            } else {
                String::from("no such item")
            }
        }
    }
}

fn tag_counts(items: &[Item]) -> HashMap<String, u32> {
    let mut counts = HashMap::new();
    for item in items {
        for tag in &item.tags {
            let c = counts.entry(tag.clone()).or_insert(0);
            *c += 1;
        }
    }
    counts
}

fn longest_name(items: &[Item]) -> &str {
    let mut longest = "";
    for item in items {
        if item.name.len() > longest.len() {
            longest = &item.name;
        }
    }
    longest
}

fn summarize(store: &Store) -> String {
    let total: u32 = store.items.iter().map(|i| i.price).sum();
    let names: Vec<&str> = store.items.iter().map(|i| i.name.as_str()).collect();
    format!("{} items, total {}: {}", names.len(), total, names.join(", "))
}

fn main() {
    let mut store = Store::new();
    let apple = make_item("apple", 3);
    let pear = make_item("pear", 5);
    let mut melon = make_item("melon", 9);
    melon.tags.push(String::from("big"));

    let events = vec![
        Event::Added(apple),
        Event::Added(pear.clone()),
        Event::Added(melon),
        Event::Discount { name: String::from("melon"), pct: 50 },
        Event::Removed(String::from("kiwi")),
    ];

    let mut results = Vec::new();
    for ev in events {
        let r = apply(&mut store, ev);
        results.push(r);
    }

    let cheap = store.cheapest();
    if let Some(item) = cheap {
        println!("cheapest: {} at {}", item.name, item.price);
    }

    let counts = tag_counts(&store.items);
    let longest = longest_name(&store.items);
    println!("{:?} {}", counts, longest);

    let removed = apply(&mut store, Event::Removed(pear.name));
    results.push(removed);

    let summary = summarize(&store);
    println!("{summary}");
    for line in &store.log {
        println!("log: {line}");
    }
    println!("{:?} {}", results, pear.price);
}
