struct Letter {
    to: String,
    body: String,
}

fn main() {
    let letter = Letter { to: String::from("Ida"), body: String::from("Hi") };
    let copy_body = false;
    let text = if copy_body {
        letter.body.clone()
    } else {
        letter.body
    };
    println!("{text}");
    println!("to {}", letter.to);
}
