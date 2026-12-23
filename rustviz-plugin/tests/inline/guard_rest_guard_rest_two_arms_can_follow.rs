enum Score {
    Points(u32, String),
    Forfeit,
}

fn classify(score: Score, bonus: bool) -> String {
    match score {
        Score::Points(p, tag) if bonus && p >= 50 => tag,
        Score::Points(50..=100, tag) => tag,
        Score::Points(_, tag) => tag,
        Score::Forfeit => String::from("none"),
    }
}

fn main() {
    println!("{}", classify(Score::Points(60, String::from("pass")), false));
}
