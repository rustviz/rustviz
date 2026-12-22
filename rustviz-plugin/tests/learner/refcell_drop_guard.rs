use std::cell::RefCell;

fn main() {
    let balance = RefCell::new(100);
    let mut account = balance.borrow_mut();
    *account -= 30;
    if *account < 50 {
        println!("low");
    }
    drop(account);
    let now = *balance.borrow();
    println!("{}", now);
}
