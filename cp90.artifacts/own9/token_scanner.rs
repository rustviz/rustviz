#[derive(Debug, PartialEq)]
enum Token<'s> {
    Number(i64),
    Word(&'s str),
    Plus,
}

struct Scanner<'s> {
    rest: &'s str,
}

impl<'s> Scanner<'s> {
    fn next_token(&mut self) -> Option<Token<'s>> {
        self.rest = self.rest.trim_start();
        if self.rest.is_empty() {
            return None;
        }
        let end = self.rest.find(' ').unwrap_or(self.rest.len());
        let (piece, rest) = self.rest.split_at(end);
        self.rest = rest;
        Some(match piece {
            "+" => Token::Plus,
            _ => match piece.parse() {
                Ok(n) => Token::Number(n),
                Err(_) => Token::Word(piece),
            },
        })
    }
}

fn main() {
    let source = String::from("12 + apples");
    let mut scanner = Scanner { rest: &source };
    let mut tokens = Vec::new();
    while let Some(token) = scanner.next_token() {
        tokens.push(token);
    }
    let words = tokens.iter().filter(|t| matches!(t, Token::Word(_))).count();
    println!("{tokens:?} {words}");
}
