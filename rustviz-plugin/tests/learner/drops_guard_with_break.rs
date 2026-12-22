use std::cell::Cell;

struct Counter<'a> {
    active: &'a Cell<i32>,
}

impl<'a> Drop for Counter<'a> {
    fn drop(&mut self) {
        self.active.set(self.active.get() - 1);
    }
}

fn main() {
    let active = Cell::new(0);
    for step in 0..3 {
        active.set(active.get() + 1);
        let counter = Counter { active: &active };
        if step == 1 {
            break;
        }
        println!("running {}", counter.active.get());
    }
    println!("left {}", active.get());
}
