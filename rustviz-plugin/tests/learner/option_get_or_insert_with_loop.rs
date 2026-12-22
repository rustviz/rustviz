fn main() {
    let mut log: Option<Vec<i32>> = None;
    for n in [3, 0, 5] {
        if n == 0 {
            continue;
        }
        let list = log.get_or_insert_with(Vec::new);
        list.push(n);
    }
    println!("{log:?}");
}
