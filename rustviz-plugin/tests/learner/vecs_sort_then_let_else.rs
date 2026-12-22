struct Player {
    name: String,
    points: u32,
}

fn main() {
    let mut players = vec![
        Player { name: String::from("Ann"), points: 3 },
        Player { name: String::from("Bob"), points: 9 },
    ];
    players.sort_by_key(|p| std::cmp::Reverse(p.points));
    let best = &players[0];
    println!("{} wins", best.name);
    let Some(last) = players.pop() else {
        return;
    };
    println!("{} loses", last.name);
}
