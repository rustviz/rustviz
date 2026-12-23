struct Scores {
    all: Vec<i32>,
    good: Vec<i32>,
    bad: u32,
}

fn sort_out(scores: &mut Scores) {
    let good = &mut scores.good;
    for score in &scores.all {
        if *score > 10 {
            good.push(*score);
        } else {
            scores.bad += 1;
        }
    }
    println!("{} good", good.len());
}
