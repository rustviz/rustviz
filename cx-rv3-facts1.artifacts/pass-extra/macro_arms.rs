macro_rules! report {
    ($arg:ident) => { println!("{}", $arg) };
}
fn main() {
    for i in 1..4 {
        let text = String::from("o");
        match i {
            1 => report!(text),
            _ => report!(text),
        }
    }
}
