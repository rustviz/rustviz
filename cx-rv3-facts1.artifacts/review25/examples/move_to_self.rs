struct Token(u32);
fn move_to_self(mut token: Token) -> u32 {
    token = token;
    token.0
}
fn consume(mut s: String) -> String {
    s = s;
    s
}
