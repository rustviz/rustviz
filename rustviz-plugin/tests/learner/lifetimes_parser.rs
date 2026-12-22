struct Parser<'a> {
    words: std::str::Split<'a, char>,
}

impl<'a> Parser<'a> {
    fn number(&mut self) -> Option<i32> {
        let word = self.words.next()?;
        let n = word.parse().ok()?;
        Some(n)
    }
}

fn main() {
    let line = String::from("4 5 x");
    let mut parser = Parser { words: line.split(' ') };
    let mut sum = 0;
    while let Some(n) = parser.number() {
        sum += n;
    }
    println!("{}", sum);
}
