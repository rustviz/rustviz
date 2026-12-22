use std::cell::Cell;

fn main() {
    let left = Cell::new(1);
    let right = Cell::new(2);
    left.swap(&right);
    let old = left.replace(10);
    if old == 2 {
        right.set(old + left.get());
    }
    let name = Cell::new(String::from("Zed"));
    let taken = name.take();
    println!("{} {} {}", taken, left.get(), right.into_inner());
}
