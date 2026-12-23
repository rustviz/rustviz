struct Teams {
    red: Vec<String>,
    blue: Vec<String>,
}

fn join(teams: &mut Teams, name: String) {
    let team = if teams.red.len() < teams.blue.len() {
        &mut teams.red
    } else {
        &mut teams.blue
    };
    team.push(name);
    println!("{} red", teams.red.len());
}
