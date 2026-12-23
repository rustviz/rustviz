fn evaluate(mut keys: Vec<char>) -> Option<Vec<u32>> {
    let mut stack = Vec::new();
    while let Some(key) = keys.pop() {
        match key.to_digit(10) {
            Some(digit) => stack.push(digit),
            None => return None,
        }
    }
    println!("{stack:?}");
    Some(stack)
}
