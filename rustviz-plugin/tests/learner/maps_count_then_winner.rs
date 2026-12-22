use std::collections::BTreeMap;

fn main() {
    let mut votes: BTreeMap<String, u32> = BTreeMap::new();
    for ballot in ["cat", "dog", "cat"] {
        *votes.entry(ballot.to_string()).or_insert(0) += 1;
    }
    let mut winner: Option<(&String, u32)> = None;
    for (name, &count) in &votes {
        if winner.is_none_or(|(_, most)| count > most) {
            winner = Some((name, count));
        }
    }
    match winner {
        Some((name, count)) => println!("{name} wins with {count}"),
        None => println!("no votes"),
    }
    votes.clear();
}
