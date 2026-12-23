fn main() {
    let mut log: Vec<String> = Vec::new();

    let mut record = |event: &str| {
        let entry = format!("[event] {}", event);
        log.push(entry);
    };
    record("door opened");
    record("light on");

    log.push(String::from("[end]"));
    for entry in &log {
        println!("{}", entry);
    }
}
