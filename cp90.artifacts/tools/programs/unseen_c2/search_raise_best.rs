struct Player {
    name: String,
    points: u32,
}

fn leader(players: &mut Vec<Player>) -> &mut Player {
    let mut best = 0;
    for i in 1..players.len() {
        if players[i].points > players[best].points {
            best = i;
        }
    }
    &mut players[best]
}

fn main() {
    let mut players = vec![
        Player { name: String::from("Kim"), points: 12 },
        Player { name: String::from("Alex"), points: 30 },
    ];
    let first = leader(&mut players);
    first.points += 5;
    println!("{} gets a bonus", first.name);

    players.sort_by_key(|p| p.points);
    for player in players {
        println!("{}: {}", player.name, player.points);
    }
}
