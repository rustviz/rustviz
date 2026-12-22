// Fixed error[E0515]: cannot return value referencing local variable `buffer`
fn greeting<'a>(buffer: &'a mut String, name: &str, late: bool) -> &'a str {
    buffer.clear();
    if late {
        buffer.push_str("good evening ");
    } else {
        buffer.push_str("hello ");
    }
    buffer.push_str(name);
    buffer.as_str()
}

fn main() {
    let mut buffer = String::new();
    for (name, late) in [("Ana", false), ("Bo", true)] {
        let text = greeting(&mut buffer, name, late);
        println!("{text}");
    }
    buffer.push('!');
    println!("{buffer}");
}
