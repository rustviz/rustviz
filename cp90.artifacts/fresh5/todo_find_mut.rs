struct Item {
    name: String,
    done: bool,
}

fn find_item<'a>(items: &'a mut Vec<Item>, name: &str) -> Option<&'a mut Item> {
    items.iter_mut().find(|item| item.name == name)
}

fn main() {
    let mut items = Vec::new();
    for name in ["laundry", "homework", "dishes"] {
        items.push(Item { name: name.to_string(), done: false });
    }

    match find_item(&mut items, "homework") {
        Some(item) => {
            item.done = true;
            println!("Finished {}", item.name);
        }
        None => println!("Not found"),
    }

    let open = items.iter().filter(|item| !item.done).count();
    println!("{} of {} still open", open, items.len());
}
