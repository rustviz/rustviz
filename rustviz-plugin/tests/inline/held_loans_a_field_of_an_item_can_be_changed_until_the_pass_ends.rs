struct Team {
    name: String,
    points: usize,
}

fn main() {
    let mut teams = vec![Team { name: String::from("Reds"), points: 1 }];
    for (i, team) in teams.iter_mut().enumerate() {
        team.points += i;
        if team.points > 0 {
            team.name.push('*');
        }
    }
    println!("{}", teams[0].name);
}
