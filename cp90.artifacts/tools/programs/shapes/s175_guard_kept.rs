fn best(scores: Vec<(String, u32)>) -> Option<String> {
    let mut top = 0;
    let mut winner = None;
    for (name, score) in scores {
        match score {
            0 => println!("{name} has nothing"),
            s if s > top => {
                top = s;
                winner = Some(name);
            }
            _ => {}
        }
    }
    winner
}
