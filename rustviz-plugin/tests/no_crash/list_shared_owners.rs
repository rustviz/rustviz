// The same walk through Rc and RefCell, where each lap clones an owner.
use std::cell::RefCell;
use std::rc::Rc;

struct Node { value: i32, next: Option<Rc<RefCell<Node>>> }

fn sum(first: Rc<RefCell<Node>>) -> i32 {
    let mut total = 0;
    let mut cur = Some(first);
    while let Some(node) = cur {
        total += node.borrow().value;
        cur = node.borrow().next.clone();
    }
    total
}
