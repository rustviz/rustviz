fn strip_zeros(code: &str) -> &str {
    let mut rest = code;
    while rest.starts_with('0') {
        rest = &rest[1..];
    }
    rest
}

fn main() {
    let ticket = String::from("000417");
    let short = strip_zeros(&ticket);
    println!("{} is short for {}", short, ticket);

    let mut shown = short;
    if shown.is_empty() {
        shown = "0";
    }
    println!("Display: {}", shown);
}
