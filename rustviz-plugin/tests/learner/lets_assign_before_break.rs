// Fixed error[E0381]: used binding `verdict` is possibly-uninitialized
fn main() {
    let guesses = [3, 9, 7];
    let secret = 7;
    let mut tries = 0;
    let verdict;
    loop {
        if tries == guesses.len() {
            verdict = String::from("gave up");
            break;
        }
        tries += 1;
        if guesses[tries - 1] == secret {
            verdict = format!("got {secret}");
            break;
        }
    }
    println!("{verdict} after {tries}");
}
