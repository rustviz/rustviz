use std::rc::Rc;

fn main() {
    let mut mine = Rc::new(vec![1, 2, 3]);
    let yours = Rc::clone(&mine);
    let list = Rc::make_mut(&mut mine);
    list.push(4);
    list.push(5);
    println!("{:?} {:?}", mine, yours);
}
