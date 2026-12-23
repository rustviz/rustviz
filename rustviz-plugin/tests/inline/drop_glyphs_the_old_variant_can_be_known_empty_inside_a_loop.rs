fn main() {
    let mut queue = vec![String::from("a"), String::from("b")];
    let mut found = None;
    while let Some(item) = queue.pop() {
        if item == "a" {
            found = Some(item);
            break;
        }
        println!("skip {item}");
    }
    println!("{:?} {}", found, queue.len());
}
