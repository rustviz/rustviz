fn main() {
    let players = vec![(String::from("Bo"), 7), (String::from("Cy"), 9)];
    let mut best: Option<(String, i32)> = None;
    for (name, points) in players {
        best = match best {
            None => Some((name, points)),
            Some((_, top)) if points > top => Some((name, points)),
            keep => keep,
        };
    }
    if let Some((name, points)) = best {
        println!("{name} wins with {points}");
    }
}
