fn make_greeter(greeting: String) -> impl Fn(&str) -> String {
    move |name| format!("{greeting}, {name}")
}

fn main() {
    let greet = make_greeter(String::from("Hi"));
    println!("{}", greet("Ann"));
}
