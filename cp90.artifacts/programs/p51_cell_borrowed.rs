use std::cell::Cell;

fn f() {
    let far = Cell::new(1);
    let r = &far;
    far.set(8);
    println!("{}", r.get());
}
