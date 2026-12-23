fn welcome(name: String, member: bool) -> usize {
    let title = String::from("Dear");
    if member {
        println!("{title} {name}, welcome back");
    } else {
        println!("{title} guest");
    }
    let length = name.len();
    println!("{length} letters");
    length
}
