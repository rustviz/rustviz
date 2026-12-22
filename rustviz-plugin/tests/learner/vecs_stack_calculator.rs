fn eval(tokens: &[&str]) -> Option<i32> {
    let mut stack = Vec::new();
    for token in tokens {
        if *token == "+" {
            let right = stack.pop()?;
            let left = stack.pop()?;
            stack.push(left + right);
        } else {
            stack.push(token.parse().ok()?);
        }
    }
    stack.pop()
}

fn main() {
    let tokens = vec!["1", "2", "+"];
    match eval(&tokens) {
        Some(answer) => println!("{answer}"),
        None => println!("bad input"),
    }
}
