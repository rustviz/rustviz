struct Player {
    name: String,
    points: u32,
}

fn main() {
    let mut players = vec![
        Player { name: String::from("Kim"), points: 12 },
        Player { name: String::from("Ravi"), points: 30 },
        Player { name: String::from("Olga"), points: 21 },
    ];

    players.sort_by(|a, b| b.points.cmp(&a.points));

    let minimum = 20;
    let qualifies = |player: &Player| player.points >= minimum;
    for player in &players {
        if qualifies(player) {
            println!("{} qualifies", player.name);
        }
    }

    let names: Vec<String> = players.into_iter().map(|player| player.name).collect();
    println!("{}", names.join(", "));
}
