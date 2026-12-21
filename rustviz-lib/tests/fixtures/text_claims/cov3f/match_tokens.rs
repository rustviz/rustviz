enum Token { If, Else }
use Token::*;

fn select(t: Token, s: String) -> usize {
    match t {
        If => drop(s),
        Else => println!("{s}"),
    }
    1
}

fn main() {
    assert_eq!(select(If, String::from("yes")), 1);
    assert_eq!(select(Else, String::from("no")), 1);
}
