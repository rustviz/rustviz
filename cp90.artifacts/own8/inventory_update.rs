#[derive(Debug, Clone)]
struct Item {
    name: String,
    count: u32,
    tags: Vec<String>,
}

fn rename(item: Item, name: &str) -> Item {
    Item { name: name.to_string(), ..item }
}

fn first_tag(item: &Item) -> Option<&str> {
    item.tags.first().map(String::as_str)
}

fn main() {
    let lamp = Item { name: "lamp".into(), count: 2, tags: vec!["home".into()] };
    let copy = lamp.clone();
    let torch = rename(lamp, "torch");
    let mut items = vec![torch, copy];
    items.sort_by(|a, b| a.name.cmp(&b.name));
    for item in &mut items {
        if let Some(tag) = first_tag(item) {
            println!("{} {}", item.name, tag);
        }
        item.count += 1;
        item.tags.push(String::from("seen"));
    }
    let Some(last) = items.pop() else { return };
    let Item { name, tags, .. } = last;
    println!("{name} {tags:?} {}", items.len());
}
