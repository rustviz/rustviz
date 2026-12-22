use std::cell::RefCell;

fn main() {
    let queue = RefCell::new(vec![1, 2, 3]);
    match queue.borrow().first() {
        Some(n) => println!("first {}", n),
        None => println!("empty"),
    }
    queue.borrow_mut().push(4);
    let last = queue.borrow_mut().pop();
    if let Some(n) = last {
        println!("last {}", n);
    }
}
