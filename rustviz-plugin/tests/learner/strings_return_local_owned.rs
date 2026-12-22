// Fixed error[E0515]: cannot return reference to local variable `text`
fn badge(name: &str, level: u32) -> String {
    let mut text = String::from(name);
    for _ in 0..level {
        text.push('*');
    }
    if level > 2 {
        return format!("<{text}>");
    }
    text
}

fn main() {
    let name = String::from("Ida");
    let small = badge(&name, 1);
    let large = badge(&name, 3);
    println!("{small} {large} {name}");
}
