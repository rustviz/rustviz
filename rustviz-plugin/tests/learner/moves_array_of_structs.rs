#[derive(Default)]
struct Team {
    name: String,
    points: u32,
}
fn main() {
    let mut teams = [Team::default(), Team::default()];
    teams[0].name = String::from("Reds");
    teams[1].name.push_str("Blues");
    for (i, team) in teams.iter_mut().enumerate() {
        team.points += i as u32;
        if team.points > 0 {
            team.name.push('*');
        }
    }
    let [reds, blues] = teams;
    let winner = if reds.points > blues.points { reds } else { blues };
    println!("{} {}", winner.name, winner.points);
}
