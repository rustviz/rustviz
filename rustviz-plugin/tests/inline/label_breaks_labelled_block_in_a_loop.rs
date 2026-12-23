fn f(inputs: Vec<String>) {
    let mut bad = Vec::new();
    for input in inputs {
        let value = 'check: {
            if let Ok(n) = input.parse::<i32>() {
                break 'check n;
            }
            bad.push(input);
            0
        };
        println!("{value}");
    }
    println!("{bad:?}");
}
