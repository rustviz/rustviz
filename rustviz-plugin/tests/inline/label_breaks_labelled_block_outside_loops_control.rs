fn f(input: String) {
    let mut bad = Vec::new();
    let value = 'check: {
        if let Ok(n) = input.parse::<i32>() {
            break 'check n;
        }
        bad.push(input);
        0
    };
    println!("{value} {bad:?}");
}
