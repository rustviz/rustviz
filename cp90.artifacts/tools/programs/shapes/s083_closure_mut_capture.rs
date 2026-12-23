fn main() {
    let mut log = Vec::new();
    let mut record = |value: i32| {
        if value > 0 {
            log.push(value);
        }
    };
    record(3);
    record(-1);
    println!("{log:?}");
}
