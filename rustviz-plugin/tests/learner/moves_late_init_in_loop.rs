fn main() {
    let guesses = vec![String::from("cat"), String::from("dog")];
    let mut tries = 0;
    let winner;
    let mut rest = guesses.into_iter();
    loop {
        tries += 1;
        let guess = rest.next().unwrap();
        if guess == "dog" {
            winner = guess;
            break;
        }
        println!("{guess} is wrong");
    }
    println!("{winner} after {tries}");
}
