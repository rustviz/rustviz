#![allow(unused)]

struct Item { code: u8, name: String }

impl Item {
    fn name(&self) -> &str {
        let label = String::new();
        {
            &self
                .name
        }
    }
}

fn saved(item: Item) {
    let owner = &item;
    let view = owner.name();
    println!("{view}");
    let next = item;
}
