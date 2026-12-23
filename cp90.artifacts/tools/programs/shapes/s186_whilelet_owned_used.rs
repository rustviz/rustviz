fn greet_all(mut names: Vec<String>, greeting: String) {
    while let Some(name) = names.pop() {
        println!("{greeting}, {name}");
    }
    println!("{} left", names.len());
    let length = greeting.len();
    println!("{length}");
}
