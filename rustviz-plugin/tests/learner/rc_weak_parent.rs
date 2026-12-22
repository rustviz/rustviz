use std::cell::RefCell;
use std::rc::{Rc, Weak};

struct Child {
    name: String,
    parent: RefCell<Weak<String>>,
}

fn main() {
    let parent = Rc::new(String::from("Ada"));
    let child = Child {
        name: String::from("Byron"),
        parent: RefCell::new(Weak::new()),
    };
    *child.parent.borrow_mut() = Rc::downgrade(&parent);
    let found = child.parent.borrow().upgrade();
    match found {
        Some(p) => println!("{} has parent {}", child.name, p),
        None => println!("{} has no parent", child.name),
    }
}
