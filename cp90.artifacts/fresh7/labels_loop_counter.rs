fn main() {
    let mut round = 0;
    let mut total = 0;

    'game: loop {
        round += 1;
        let mut roll = 0;
        loop {
            roll += 1;
            total += roll * round;
            if total > 50 {
                println!("Over 50, game ends");
                break 'game;
            }
            if roll == 3 {
                break;
            }
        }
        println!("Round {} done, total {}", round, total);
    }

    println!("{} rounds, total {}", round, total);
}
