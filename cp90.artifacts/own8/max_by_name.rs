struct Team {
    name: String,
    points: i32,
}

fn leader<'t>(teams: &'t [Team]) -> Option<&'t Team> {
    let mut best = teams.first()?;
    for team in &teams[1..] {
        if team.points > best.points {
            best = team;
        }
    }
    Some(best)
}

fn main() {
    let mut teams = vec![
        Team { name: String::from("Red"), points: 4 },
        Team { name: String::from("Blue"), points: 7 },
    ];
    let mut history: Vec<String> = Vec::new();
    if let Some(team) = leader(&teams) {
        history.push(team.name.clone());
    }
    let red = &mut teams[0];
    red.points += 5;
    let name = &red.name;
    println!("{name} catches up");
    let top = leader(&teams).map(|t| t.name.as_str()).unwrap_or("nobody");
    history.push(top.to_string());
    println!("{}", history.join(" then "));
}
