fn record(log: &mut Vec<String>, loud: bool) {
    let mut write = |text: &str| {
        if loud {
            log.push(text.to_uppercase());
        } else {
            log.push(text.to_string());
        }
    };
    write("start");
    write("stop");
    println!("{} lines", log.len());
}
