fn guess(words: Vec<String>) -> String {
    let winner;
    let mut it = words.into_iter();
    loop {
        let guess = it.next().unwrap();
        if guess == "dog" {
            winner = guess;
            break;
        }
        println!("no");
        println!("next");
    }
    winner
}
fn main() { guess(vec![String::from("dog")]); }
