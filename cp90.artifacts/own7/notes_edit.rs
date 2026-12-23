#[derive(Default)]
struct Notes {
    items: Vec<String>,
    title: Option<String>,
}

impl Notes {
    fn titled(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    fn edit(&mut self, at: usize) -> Option<&mut String> {
        self.items.get_mut(at)
    }

    fn remove_empty(&mut self) {
        self.items.retain(|item| !item.trim().is_empty());
    }
}

fn main() {
    let mut notes = Notes::default().titled("Today");
    notes.items.push("milk".to_string());
    notes.items.push(String::new());
    if let Some(note) = notes.edit(0) {
        note.push_str(" and bread");
    }
    match notes.edit(5) {
        Some(note) => note.clear(),
        None => println!("no such note"),
    }
    notes.remove_empty();
    let title = notes.title.as_deref().unwrap_or("untitled");
    println!("{}: {}", title, notes.items.join(", "));
    let title = notes.title.take();
    println!("{title:?} {}", notes.items.len());
}
