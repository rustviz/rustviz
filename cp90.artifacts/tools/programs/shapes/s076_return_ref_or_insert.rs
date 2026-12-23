fn newest(log: &mut Vec<String>) -> &String {
    if log.is_empty() {
        log.push(String::from("start"));
        return &log[0];
    }
    let last = log.len() - 1;
    &log[last]
}
