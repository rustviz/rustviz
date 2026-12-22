use std::rc::Rc;

fn main() {
    let owner = Rc::new(5);
    let watcher = Rc::downgrade(&owner);
    if let Some(value) = watcher.upgrade() {
        println!("alive {}", value);
    }
    drop(owner);
    let Some(value) = watcher.upgrade() else {
        println!("gone");
        return;
    };
    println!("still {}", value);
}
