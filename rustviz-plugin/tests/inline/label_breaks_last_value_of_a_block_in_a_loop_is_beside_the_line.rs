fn f(inputs: Vec<String>) {
    for input in inputs {
        let value = 'check: {
            if let Ok(n) = input.parse::<i32>() {
                break 'check n;
            }
            0
        };
        println!("{value}");
    }
}
