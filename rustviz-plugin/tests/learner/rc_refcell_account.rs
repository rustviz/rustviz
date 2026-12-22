use std::cell::RefCell;
use std::rc::Rc;

fn main() {
    let account = Rc::new(RefCell::new(50));
    let partner = Rc::clone(&account);
    for amount in [20, 40, 60] {
        let mut money = partner.borrow_mut();
        if *money < amount {
            println!("cannot take {}", amount);
            break;
        }
        *money -= amount;
    }
    println!("{}", account.borrow());
}
