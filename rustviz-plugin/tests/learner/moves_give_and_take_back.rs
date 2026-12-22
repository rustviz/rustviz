fn shout(mut text: String) -> String {
    text.push('!');
    text
}

fn length(text: String) -> (String, usize) {
    let len = text.len();
    (text, len)
}

fn main() {
    let greeting = String::from("hello");
    let greeting = shout(greeting);
    let (greeting, len) = length(greeting);
    if len > 5 {
        println!("{greeting} is long");
    } else {
        println!("{greeting}: {len}");
    }
}
