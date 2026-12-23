use std::collections::HashSet;

struct Round {
    word: String,
    tried: HashSet<char>,
    left: u8,
}

impl Round {
    fn guess(&mut self, c: char) -> bool {
        if !self.tried.insert(c) {
            return false;
        }
        let hit = self.word.contains(c);
        if !hit {
            self.left -= 1;
        }
        hit
    }

    fn shown(&self) -> String {
        self.word.chars().map(|c| if self.tried.contains(&c) { c } else { '_' }).collect()
    }
}

fn main() {
    let mut round = Round { word: String::from("rust"), tried: HashSet::new(), left: 3 };
    let guesses = "raxs";
    for c in guesses.chars() {
        let hit = round.guess(c);
        println!("{} {} {}", c, if hit { "yes" } else { "no" }, round.shown());
        if round.left == 0 {
            break;
        }
    }
    let Round { word, left, .. } = round;
    println!("{word} {left}");
}
