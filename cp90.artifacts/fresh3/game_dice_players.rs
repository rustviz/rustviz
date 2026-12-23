struct Player {
    name: String,
    score: u32,
}

impl Player {
    fn new(name: &str) -> Self {
        Player { name: name.to_string(), score: 0 }
    }

    fn add_roll(&mut self, roll: u32) {
        self.score += roll;
    }
}

fn main() {
    let mut anna = Player::new("Anna");
    let mut ben = Player::new("Ben");
    let rolls = vec![3, 6, 2, 5];

    for (i, roll) in rolls.iter().enumerate() {
        if i % 2 == 0 {
            anna.add_roll(*roll);
        } else {
            ben.add_roll(*roll);
        }
    }

    let winner = if anna.score > ben.score { &anna } else { &ben };
    println!("{} wins with {} points", winner.name, winner.score);
}
