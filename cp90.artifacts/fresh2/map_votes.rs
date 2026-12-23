use std::collections::HashMap;

fn winner(votes: &HashMap<String, u32>) -> Option<&String> {
    let mut best: Option<&String> = None;
    let mut most = 0;
    for (name, count) in votes {
        if *count > most {
            most = *count;
            best = Some(name);
        }
    }
    best
}

fn main() {
    let ballots = ["Ann", "Bob", "Ann", "Cleo", "Ann"];
    let mut votes: HashMap<String, u32> = HashMap::new();
    for ballot in ballots {
        *votes.entry(ballot.to_string()).or_insert(0) += 1;
    }

    match winner(&votes) {
        Some(name) => println!("{} wins", name),
        None => println!("Nobody voted"),
    }
}
