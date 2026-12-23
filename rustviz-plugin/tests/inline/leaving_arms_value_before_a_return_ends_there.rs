fn guess(words: Vec<String>) -> usize {
    let winner: String;
    for guess in words {
        if guess == "dog" {
            winner = guess;
            println!("{}", winner);
            return winner.len();
        }
        println!("no");
        println!("next");
    }
    0
}
fn main() { guess(vec![String::from("dog")]); }
