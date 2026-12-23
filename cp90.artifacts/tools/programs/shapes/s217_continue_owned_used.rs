fn list_others(names: &[String], me: String) {
    for name in names {
        if *name == me {
            println!("that is me");
            continue;
        }
        println!("{name} is a friend of {me}");
    }
    println!("bye, {me}");
}
