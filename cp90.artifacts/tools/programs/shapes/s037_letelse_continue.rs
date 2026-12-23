fn sum_all(words: &[&str]) -> i32 {
    let mut seen = Vec::new();
    let mut total = 0;
    for word in words {
        let Ok(number) = word.parse::<i32>() else {
            continue;
        };
        seen.push(number);
        total += number;
    }
    println!("{seen:?}");
    total
}
