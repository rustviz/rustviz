use std::rc::Rc as Shared;
use std::sync::Arc as AlsoShared;
struct Rc(String);
struct Arc(String);
fn main() {
    let a = Shared::new(1);
    let b = AlsoShared::new(1);
    let c = Rc(String::from("local"));
    let d = Arc(String::from("local"));
    let e = Some(Shared::clone(&a));
    println!("{} {} {} {} {:?}", a, b, c.0, d.0, e);
}
