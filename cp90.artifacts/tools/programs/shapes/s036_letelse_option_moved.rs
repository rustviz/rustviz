fn greet(name: Option<String>) {
    let Some(name) = name else {
        println!("who are you?");
        return;
    };
    println!("welcome {name}");
}
