fn main() {
    let secret = 7;
    let mut guesses = vec![7, 12, 3];
    let mut tries = 0;

    loop {
        let guess = match guesses.pop() {
            Some(number) => number,
            None => break,
        };
        tries += 1;

        if guess != secret {
            println!("{} is wrong", guess);
            continue;
        }
        println!("Found it after {} tries", tries);
        break;
    }

    println!("{} guesses unused", guesses.len());
}
