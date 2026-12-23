fn guess(secret: String, guesses: &[&str]) {
    let mut tries = 0;
    loop {
        if tries == guesses.len() || guesses[tries] == secret {
            break;
        }
        tries += 1;
    }
    println!("{secret}");
}
