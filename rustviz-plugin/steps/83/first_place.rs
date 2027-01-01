fn main() {
    let red = String::from("Robins");
    let blue = String::from("Swallows");
    let red_score = 6;
    let blue_score = 4;
    let final_round = true;
    let winner;

    if red_score == blue_score || !final_round {
        winner = String::from("Undecided");
    } else if red_score > blue_score && final_round {
        winner = red;
    } else {
        winner = blue;
    }
    println!("Winner: {winner}");
}
