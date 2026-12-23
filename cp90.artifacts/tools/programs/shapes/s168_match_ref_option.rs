fn pair_up(left: Option<String>, right: Option<String>) -> Option<String> {
    let winner = match (&left, &right) {
        (Some(a), Some(b)) if a.len() < b.len() => right,
        (Some(_), _) => left,
        (None, _) => right,
    };
    println!("winner: {winner:?}");
    winner
}
