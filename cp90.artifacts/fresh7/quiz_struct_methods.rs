struct Quiz {
    score: u32,
    asked: u32,
}

impl Quiz {
    fn new() -> Quiz {
        Quiz { score: 0, asked: 0 }
    }

    fn answer(&mut self, given: &str, correct: &str) -> bool {
        self.asked += 1;
        if given.trim().to_lowercase() == correct {
            self.score += 1;
            return true;
        }
        false
    }

    fn percent(&self) -> u32 {
        if self.asked == 0 {
            return 0;
        }
        self.score * 100 / self.asked
    }
}

fn main() {
    let mut quiz = Quiz::new();
    let first = quiz.answer("Paris", "paris");
    println!("First answer right: {}", first);
    quiz.answer(" 7 ", "8");
    println!("You got {}%", quiz.percent());
}
