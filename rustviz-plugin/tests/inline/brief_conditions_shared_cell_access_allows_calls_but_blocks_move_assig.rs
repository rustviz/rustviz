use std::cell::Cell;
pub fn example() {
    let mut c = Cell::new(1);
    let r = &c;
    r.set(2);
    println!("{}", c.get());
    println!("{}", r.get());
}
