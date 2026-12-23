fn color(level: &Result<u32, String>) -> String {
    let color;
    match level {
        Ok(number) if *number > 5 => color = String::from("red"),
        Ok(_) => color = String::from("green"),
        Err(problem) => {
            println!("{problem}");
            color = String::from("gray");
        }
    }
    println!("{color}");
    color
}
