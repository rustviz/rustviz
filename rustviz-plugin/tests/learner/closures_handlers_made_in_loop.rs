fn main() {
    let names = vec![String::from("save"), String::from("quit")];
    let mut handlers: Vec<Box<dyn Fn(u32) -> String>> = Vec::new();
    for name in &names {
        let name = name.clone();
        handlers.push(Box::new(move |key| format!("{name} on key {key}")));
    }
    for (key, handler) in handlers.iter().enumerate() {
        println!("{}", handler(key as u32));
    }
    println!("{names:?}");
}
