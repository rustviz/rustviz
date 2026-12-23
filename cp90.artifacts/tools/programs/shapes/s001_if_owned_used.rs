fn describe(count: usize) {
    let label = String::from("apples");
    if count > 10 {
        println!("many {label}");
    }
    println!("{count} {label}");
}
