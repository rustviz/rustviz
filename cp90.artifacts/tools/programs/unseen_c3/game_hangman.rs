struct Hangman {
    word: String,
    guessed: Vec<char>,
    mistakes: u8,
}

impl Hangman {
    fn guess(&mut self, letter: char) {
        if !self.word.contains(letter) {
            self.mistakes += 1;
        }
        self.guessed.push(letter);
    }

    fn display(&self) -> String {
        let mut shown = String::new();
        for c in self.word.chars() {
            if self.guessed.contains(&c) {
                shown.push(c);
            } else {
                shown.push('_');
            }
        }
        shown
    }
}

fn main() {
    let word = String::from("ferris");
    let mut game = Hangman { word, guessed: Vec::new(), mistakes: 0 };
    game.guess('r');
    game.guess('a');
    let shown = game.display();
    println!("{} ({} mistakes)", shown, game.mistakes);
}
