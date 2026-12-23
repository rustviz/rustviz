fn login(user: String, tries: u32) -> bool {
    let greeting = format!("hello {user}");
    if tries > 3 {
        println!("{user} is locked out");
        return false;
    }
    println!("{greeting}");
    println!("{user} is in");
    true
}
