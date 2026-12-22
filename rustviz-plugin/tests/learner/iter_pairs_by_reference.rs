// Fixed error[E0507]: cannot move out of a shared reference
fn main() {
    let players = vec![(String::from("Ana"), 12), (String::from("Bo"), 30)];
    let mut best = "";
    let mut high = 0;
    for (name, points) in &players {
        if *points <= high {
            continue;
        }
        high = *points;
        best = name;
    }
    println!("{best} leads with {high}");
    println!("{} players", players.len());
}
