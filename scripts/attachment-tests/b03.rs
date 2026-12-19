fn main() {
    let mut log = Vec::new();
    let mut add = |s: &str| {
        log.push(s.to_string());
    };
    add("a");
    add("b");
    let n = log.len();
    log.push(String::from("c"));
    println!("{}", n);
}
