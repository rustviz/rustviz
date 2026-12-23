fn main() {
    let secret = 7;
    let rounds = vec![vec![1, 9, 4], vec![3, 7, 2], vec![7]];
    let mut tries = 0;

    let winner = 'game: loop {
        for (number, guesses) in rounds.iter().enumerate() {
            for guess in guesses {
                tries += 1;
                if *guess == secret {
                    break 'game Some(number);
                }
            }
            println!("Round {} is over", number);
        }
        break None;
    };

    match winner {
        Some(round) => println!("Won in round {} after {} tries", round, tries),
        None => println!("Nobody won after {} tries", tries),
    }
}
