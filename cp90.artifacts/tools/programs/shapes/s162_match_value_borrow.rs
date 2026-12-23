fn choose(first: String, second: String, day: u32) {
    let chosen = match day {
        0 => &first,
        1 => &second,
        _ => "nothing",
    };
    println!("today: {chosen}");
    drop(first);
    println!("other: {second}");
}
