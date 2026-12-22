fn main() {
    for word in ["hi", "bye"] {
        let text = Some(String::from(word));
        match text {
            None => println!("none"),
            Some(s) => println!("{}", s),
        }
    }
}
