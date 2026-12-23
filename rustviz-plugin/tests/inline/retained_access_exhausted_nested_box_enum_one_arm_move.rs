// combo: nested_box + user_enum + arm_move: moving payload out of Box<Box<Token>> in only one match arm leaves a drop flag for the inner payload
enum Token {
    Ident(String),
    Number(i32),
}

fn take_ident(tok: Box<Box<Token>>, take: bool) -> usize {
    let mut len = 0;
    if take {
        match **tok {
            Token::Ident(name) => len = name.len(),
            Token::Number(n) => len = n as usize,
        }
    }
    len
}

fn main() {
    let b = Box::new(Box::new(Token::Ident(String::from("foo"))));
    let _ = take_ident(b, true);
}
