fn guess(secret: String, guesses: &[&str]) -> usize {
    let mut tries = 0;
    let used = loop {
        if tries == guesses.len() || guesses[tries] == secret {
            break tries;
        }
        tries += 1;
    };
    println!("the secret was {secret}");
    used
}
