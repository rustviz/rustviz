// CR24: the guards g in the if's arms each go out of scope once, at their
// arm's end; only the loop's g is dropped at the end of each pass.
use std::cell::RefCell;
fn main() {
    let c = RefCell::new(String::from("a"));
    let flag = true;
    if flag {
        let g = c.borrow();
        println!("{}", g.len());
    } else {
        let g = c.borrow_mut();
        println!("{}", g.len());
    }
    for _ in 0..2 { let g = c.borrow(); println!("{}", g); }
}
