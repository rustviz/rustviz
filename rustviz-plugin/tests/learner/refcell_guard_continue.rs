use std::cell::RefCell;

fn main() {
    let queue = RefCell::new(vec![1, 2, 3]);
    while let Some(job) = queue.borrow_mut().pop() {
        if job == 2 {
            continue;
        }
        println!("{}", job);
    }
}
