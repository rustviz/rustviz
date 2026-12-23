fn main() {
    let mut queue = vec![String::from("Ana"), String::from("Ben")];
    match queue.first() {
        Some(name) => println!("next is {name}"),
        None => queue.push(String::from("nobody")),
    }
    queue.push(String::from("Cleo"));
    println!("{queue:?}");
}
