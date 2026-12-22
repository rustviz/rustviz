use std::cell::RefCell;

fn main() {
    let left = RefCell::new(String::from("salt"));
    let right = RefCell::new(String::from("pepper"));
    let mut a = left.borrow_mut();
    let mut b = right.borrow_mut();
    std::mem::swap(&mut *a, &mut *b);
    println!("{} {}", a, b);
    drop(b);
    a.push('!');
    drop(a);
    println!("{} {}", left.borrow(), right.borrow());
}
