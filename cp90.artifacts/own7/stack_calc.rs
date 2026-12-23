fn evaluate(input: &str) -> Result<i64, String> {
    let mut stack: Vec<i64> = Vec::new();
    for token in input.split(' ') {
        match token {
            "+" | "*" => {
                let b = stack.pop().ok_or("empty stack")?;
                let a = stack.pop().ok_or("empty stack")?;
                stack.push(if token == "+" { a + b } else { a * b });
            }
            other => {
                let n: i64 = other.parse().map_err(|e| format!("{}: {:?}", other, e))?;
                stack.push(n);
            }
        }
    }
    stack.pop().ok_or_else(|| String::from("nothing left"))
}

fn main() {
    for line in ["1 2 +", "3 x *", "+"] {
        match evaluate(line) {
            Ok(n) => println!("{} = {}", line, n),
            Err(message) => println!("{} failed: {}", line, message),
        }
    }
}
