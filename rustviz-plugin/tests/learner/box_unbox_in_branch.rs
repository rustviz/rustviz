fn main() {
    let first = Box::new(String::from("apple"));
    let second = Box::new(String::from("pear"));
    let pick_first = first.len() > second.len();
    let fruit = if pick_first {
        *first
    } else {
        println!("not {}", first);
        *second
    };
    println!("{}", fruit);
}
