use std::sync::RwLock;

fn main() {
    let names = RwLock::new(vec![String::from("Ann")]);
    for name in [String::from("Bo"), String::new()] {
        if name.is_empty() {
            continue;
        }
        let mut list = names.write().unwrap();
        list.push(name);
        drop(list);
    }
    println!("{:?}", names.read().unwrap());
}
