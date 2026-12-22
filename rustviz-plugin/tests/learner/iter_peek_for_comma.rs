fn main() {
    let mut fruits = vec![String::from("fig"), String::from("lime"), String::from("pear")];
    let mut line = String::new();
    let mut iter = fruits.iter().peekable();
    while let Some(fruit) = iter.next() {
        line.push_str(fruit);
        if iter.peek().is_some() {
            line.push_str(", ");
        }
    }
    println!("{line}");
    fruits.truncate(1);
    println!("{fruits:?}");
}
