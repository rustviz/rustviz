#[derive(Debug)]
struct Player {
    name: String,
    score: u32,
}

fn better<'a>(a: &'a mut Player, b: &'a mut Player) -> &'a mut Player {
    if a.score > b.score { a } else { b }
}

fn main() {
    let mut ann = Player { name: String::from("Ann"), score: 3 };
    let mut bo = Player { name: "Bo".into(), score: 5 };
    let winner = better(&mut ann, &mut bo);
    winner.score += 10;
    let name = winner.name.clone();
    std::mem::swap(&mut ann, &mut bo);
    println!("{} won: {:?} {:?}", name, ann, bo);
    let Player { name, score } = ann;
    println!("{name} has {score}");
    let team = vec![bo, Player { name, score: 0 }];
    let total: u32 = team.iter().map(|p| p.score).sum();
    println!("{total}");
}
