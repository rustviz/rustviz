fn clean(input: String) -> String {
    let input = input.trim();
    if input.is_empty() {
        return String::from("none");
    }
    let mut result = input.to_string();
    if !result.ends_with('.') {
        result.push('.');
    }
    result
}

fn main() {
    let raw = String::from("  hi  ");
    let done = clean(raw);
    println!("{done}");
}
