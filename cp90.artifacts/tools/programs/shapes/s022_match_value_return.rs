fn next_state(log: &str, light: u8) -> String {
    let mut line = String::from(log);
    let seconds = match light {
        0 => 30,
        1 => 5,
        _ => return line,
    };
    line.push_str(" on");
    println!("{seconds}");
    line
}
