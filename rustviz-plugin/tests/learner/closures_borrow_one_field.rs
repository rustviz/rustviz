struct Player {
    name: String,
    score: u32,
}

fn main() {
    let mut player = Player { name: String::from("Ida"), score: 0 };
    let mut hit = |points: u32| player.score += points;
    hit(5);
    println!("{} is playing", player.name);
    hit(10);
    if player.score > 10 {
        player.name.push_str(" the Great");
    }
    println!("{} has {}", player.name, player.score);
}
