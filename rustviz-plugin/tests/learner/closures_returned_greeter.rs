fn make_greeter(greeting: String) -> impl Fn(&str) -> String {
    move |name| format!("{greeting}, {name}")
}

fn main() {
    let word = String::from("Hello");
    let greet = make_greeter(word);
    let mut lines = Vec::new();
    for name in ["Ann", "Bob"] {
        lines.push(greet(name));
    }
    drop(greet);
    println!("{:?}", lines);
}
