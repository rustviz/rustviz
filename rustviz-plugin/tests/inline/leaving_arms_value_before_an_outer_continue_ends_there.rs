fn guess(rows: Vec<Vec<String>>) -> usize {
    let mut n = 0;
    'outer: for row in rows {
        let winner: String;
        for guess in row {
            if guess == "dog" {
                winner = guess;
                n += winner.len();
                continue 'outer;
            }
            println!("no");
            println!("next");
        }
        n += 1;
    }
    n
}
fn main() { guess(vec![vec![String::from("dog")]]); }
