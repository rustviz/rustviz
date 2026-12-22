use std::cell::Cell;

struct Door {
    opened: Cell<u32>,
    label: String,
}

impl Door {
    fn open(&self) -> &str {
        self.opened.set(self.opened.get() + 1);
        &self.label
    }
}

fn main() {
    let door = Door { opened: Cell::new(0), label: String::from("front") };
    let label = door.open();
    door.open();
    println!("{} {}", label, door.opened.get());
}
