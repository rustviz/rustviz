fn step(position: &mut i32, command: &str) {
    match command {
        "up" if *position < 10 => *position += 1,
        "down" if *position > 0 => *position -= 1,
        "stop" => return,
        _ => println!("ignored"),
    }
    println!("{position}");
}
