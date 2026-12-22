fn main() {
    let guess = String::from(" 42 ");
    let guess = guess.trim();
    println!("trimmed {guess}");
    let guess: i32 = match guess.parse() {
        Ok(n) => n,
        Err(_) => {
            println!("please type a number");
            return;
        }
    };
    let guess = guess + 1;
    println!("{guess}");
}
