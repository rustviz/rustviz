// Fixed error[E0597]: `text` does not live long enough
struct Parser {
    text: String,
    errors: u32,
}

impl Parser {
    fn number(&mut self, place: usize) -> Option<i32> {
        let word = self.text.split(',').nth(place)?;
        match word.trim().parse() {
            Ok(number) => Some(number),
            Err(_) => {
                self.errors += 1;
                None
            }
        }
    }
}

fn main() {
    let mut parser = {
        let text = String::from("4, five, 6");
        Parser { text, errors: 0 }
    };
    println!("{:?} {:?}", parser.number(0), parser.number(1));
    println!("{} errors", parser.errors);
}
