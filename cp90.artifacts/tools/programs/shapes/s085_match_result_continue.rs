fn main() {
    let inputs = ["12", "x", "7"];
    let mut numbers = Vec::new();
    for input in inputs {
        let number: i32 = match input.parse() {
            Ok(number) => number,
            Err(_) => continue,
        };
        numbers.push(number);
    }
    println!("{numbers:?}");
}
