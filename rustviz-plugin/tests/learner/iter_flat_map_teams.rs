fn main() {
    let teams = vec![vec!["Ana", "Bo"], vec!["Cy"]];
    let captain = "Bo";
    let players: Vec<String> = teams
        .iter()
        .flat_map(|team| team.iter().map(|name| format!("{name}/{}", team.len())))
        .collect();
    println!("{players:?}");
    let has_captain = teams.iter().any(|team| team.contains(&captain));
    if has_captain {
        println!("{captain} plays");
    }
}
