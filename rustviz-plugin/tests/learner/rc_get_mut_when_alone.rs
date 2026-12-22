use std::rc::Rc;

fn main() {
    let mut score = Rc::new(1);
    let keep = Rc::clone(&score);
    for round in 0..2 {
        if let Some(value) = Rc::get_mut(&mut score) {
            *value += round;
            continue;
        }
        println!("still shared");
    }
    println!("{score} {keep}");
}
