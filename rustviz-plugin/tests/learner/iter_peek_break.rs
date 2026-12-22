fn main() {
    let mut chars = "12".chars().peekable();
    if std::env::args().count() == 1 {
        while let Some(next) = chars.peek() {
            if *next == '2' {
                break;
            }
            chars.next();
        }
    }
    println!("{:?}", chars.next());
}
