use std::rc::Rc;

fn main() {
    let mut list = Rc::new(vec![1, 2]);
    let copy = Rc::clone(&list);
    if list.len() < 3 {
        let own = Rc::make_mut(&mut list);
        own.push(3);
    }
    println!("{list:?} {copy:?}");
}
