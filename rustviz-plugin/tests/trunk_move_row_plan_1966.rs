fn consume(_: String) {}

fn main() {
    let text = String::new();


    consume(text);

    let other = String::new();
    consume(other);
}
