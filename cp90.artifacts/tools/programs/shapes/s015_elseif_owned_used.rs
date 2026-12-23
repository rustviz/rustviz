fn grade(name: String, points: u32) {
    if points >= 90 {
        println!("{name}: A");
    } else if points >= 75 {
        println!("{name}: B");
    } else {
        println!("{name}: C");
    }
    println!("done with {name}");
}
