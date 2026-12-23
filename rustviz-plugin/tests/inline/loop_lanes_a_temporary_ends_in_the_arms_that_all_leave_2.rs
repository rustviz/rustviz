fn main() {
    let words = vec![String::from("a"), String::from("bcd")];
    let mut left = words.len();
    let word = String::from("x");
    loop {
        match left {
            0 => break,
            1 => println!("{word}"),
            _ => println!("-"),
        }
        left -= 1;
    }
    println!("{word}");
}
