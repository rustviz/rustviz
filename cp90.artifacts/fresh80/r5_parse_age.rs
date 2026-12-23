fn main() {
    let input = String::from("42");
    let parsed = input.parse::<u32>();

    let age = match parsed {
        Ok(number) => number,
        Err(error) => {
            println!("{} is not a number: {}", input, error);
            0
        }
    };

    if age >= 18 {
        println!("{} is an adult age", age);
    } else {
        println!("{} is a child's age", age);
    }
}
