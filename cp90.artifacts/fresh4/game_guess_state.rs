struct Game {
    secret: u32,
    tries: u32,
    finished: bool,
}

impl Game {
    fn new(secret: u32) -> Game {
        Game { secret, tries: 0, finished: false }
    }

    fn guess(&mut self, number: u32) -> &str {
        self.tries += 1;
        if number < self.secret {
            "Too small!"
        } else if number > self.secret {
            "Too big!"
        } else {
            self.finished = true;
            "Correct!"
        }
    }
}

fn main() {
    let mut game = Game::new(42);
    let guesses = [10, 60, 42];
    for number in guesses {
        let answer = game.guess(number);
        println!("{}: {}", number, answer);
    }
    println!("Finished: {} after {} tries", game.finished, game.tries);
}
