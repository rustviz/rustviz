fn main() {
    let input = String::from(" 25 ");
    let input = input.trim();
    let input: i32 = match input.parse() {
        Ok(number) => number,
        Err(_) => 0,
    };
    let input = input * 2;
    println!("Twice the input is {}", input);

    let label = "result";
    {
        let label = String::from("inner result");
        println!("{}: {}", label, input);
    }
    println!("{}: {}", label, input);
}
