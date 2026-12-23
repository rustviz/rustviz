fn main() {
    let name = String::from("Zoe");
    let loud = true;
    let greet = move || {
        if loud {
            println!("HELLO {name}");
        } else {
            println!("hello {name}");
        }
    };
    greet();
    greet();
}
