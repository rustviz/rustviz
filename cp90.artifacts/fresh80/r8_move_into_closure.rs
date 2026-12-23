fn main() {
    let password = String::from("tulip");
    let limit = 3;

    let check = move |attempt: &str| attempt == password;

    if check("rose") {
        println!("Welcome");
    } else {
        println!("Wrong, {} attempts allowed", limit);
    }

    let second = check("tulip");
    println!("Second attempt: {}", second);
}
