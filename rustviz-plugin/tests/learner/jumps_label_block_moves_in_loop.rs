fn main() {
    let inputs = vec![String::from("12"), String::from("x"), String::from("7")];
    let mut total = 0;
    let mut bad = Vec::new();
    for input in inputs {
        let value = 'check: {
            if let Ok(n) = input.parse::<i32>() {
                break 'check n;
            }
            bad.push(input);
            0
        };
        total += value;
    }
    println!("{total}, bad: {bad:?}");
}
