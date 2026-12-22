fn main() {
    let mut log = Vec::new();
    let mut note = |text: &str| log.push(text.to_string());
    note("start");
    for i in 0..3 {
        if i == 1 {
            continue;
        }
        note("step");
    }
    let last = log.last();
    println!("{:?}", last);
    log.clear();
}
