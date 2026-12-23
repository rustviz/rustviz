fn is_balanced(text: &str) -> bool {
    let mut stack = Vec::new();
    for c in text.chars() {
        if c == '(' || c == '[' {
            stack.push(c);
        } else if c == ')' || c == ']' {
            let open = match stack.pop() {
                Some(open) => open,
                None => return false,
            };
            if open == '(' && c != ')' {
                return false;
            }
            if open == '[' && c != ']' {
                return false;
            }
        }
    }
    stack.is_empty()
}

fn main() {
    let good = String::from("(a [b] c)");
    let bad = String::from("(a [b) c]");
    println!("{}: {}", good, is_balanced(&good));
    println!("{}: {}", bad, is_balanced(&bad));
}
