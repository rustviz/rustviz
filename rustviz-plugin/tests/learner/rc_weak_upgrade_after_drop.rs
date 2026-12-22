use std::rc::Rc;

fn main() {
    let owner = Rc::new(5);
    let watcher = Rc::downgrade(&owner);
    if let Some(value) = watcher.upgrade() {
        println!("{value}");
    }
    drop(owner);
    match watcher.upgrade() {
        Some(value) => println!("{value}"),
        None => println!("no owner left"),
    }
}
