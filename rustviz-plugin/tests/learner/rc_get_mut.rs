use std::rc::Rc;

fn main() {
    let mut score = Rc::new(10);
    if let Some(value) = Rc::get_mut(&mut score) {
        *value += 1;
    }
    let copy = Rc::clone(&score);
    match Rc::get_mut(&mut score) {
        Some(value) => *value += 1,
        None => println!("still shared: {}", copy),
    }
    println!("{}", score);
}
