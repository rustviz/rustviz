fn main() {
    let input = String::from("4 x 15 y");
    let mut bad = Vec::new();
    let numbers: Vec<i32> = input
        .split(' ')
        .filter_map(|word| match word.parse() {
            Ok(number) => Some(number),
            Err(_) => {
                bad.push(word);
                None
            }
        })
        .collect();
    println!("{numbers:?}, skipped {bad:?}");
    drop(input);
}
