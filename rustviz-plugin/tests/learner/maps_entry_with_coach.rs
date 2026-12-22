use std::collections::HashMap;

fn main() {
    let players = vec![("red", String::from("Ida")), ("blue", String::from("Per"))];
    let mut teams = HashMap::new();
    for (team, player) in players {
        let members = teams.entry(team).or_insert_with(|| vec![String::from("coach")]);
        members.push(player);
        println!("{team} has {}", members.len());
    }
    if let Some(red) = teams.remove("red") {
        for name in red {
            println!("{name}");
        }
    }
    println!("{} team left", teams.len());
}
