fn speed_text(speed: i32) -> String {
    let warning;
    match speed {
        n if n < 0 => warning = String::from("backwards"),
        n if n > 100 => warning = format!("{n} is too fast"),
        _ => warning = String::new(),
    }
    if !warning.is_empty() {
        println!("{warning}");
    }
    warning
}
