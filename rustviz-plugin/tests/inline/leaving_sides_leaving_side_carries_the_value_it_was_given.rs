fn main() {
    let guesses = [3, 9, 7];
    let mut tries = 0;
    let verdict;
    loop {
        if tries == guesses.len() {
            verdict = String::from("gave up");
            break;
        }
        tries += 1;
        if guesses[tries - 1] == 7 {
            verdict = String::from("got it");
            break;
        }
    }
    println!("{verdict} after {tries}");
}
