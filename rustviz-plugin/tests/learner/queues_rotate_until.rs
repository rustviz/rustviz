use std::collections::VecDeque;

fn main() {
    let mut players = VecDeque::from(["Ann", "Bob", "Cy"]);
    let mut turn = 0;
    let winner = loop {
        turn += 1;
        let Some(player) = players.pop_front() else {
            break "nobody";
        };
        if turn == 5 {
            break player;
        }
        players.push_back(player);
    };
    println!("{winner} of {}", players.len());
}
