struct Game {
    health: i32,
    log: Vec<String>,
}

impl Game {
    fn step(&mut self, action: &str) -> bool {
        match action {
            "rest" => self.health += 1,
            "fight" => self.health -= 5,
            other => self.log.push(format!("can't {other}")),
        }
        self.health > 0
    }
}

fn main() {
    let mut game = Game { health: 6, log: Vec::new() };
    for action in ["fight", "dance", "fight", "rest"] {
        let alive = game.step(action);
        if !alive {
            game.log.push(String::from("game over"));
            break;
        }
    }
    let Game { health, log } = game;
    println!("{health} {log:?}");
}
