fn main() {
    let mut lives = 3;
    let mut log = String::new();
    'game: loop {
        let mut rolls = vec![4, 6, 1];
        while let Some(roll) = rolls.pop() {
            log.push_str("r");
            if roll == 6 {
                break 'game;
            }
            if roll == 1 {
                lives -= 1;
            }
        }
        println!("{lives} lives");
    }
    println!("{log} {lives}");
}
