fn first_word(text: Result<String, String>) -> usize {
    let line = match text {
        Ok(line) => line,
        Err(why) => {
            println!("error: {why}");
            return 0;
        }
    };
    let words = line.split(' ').count();
    println!("{line}");
    words
}
fn main() {
    println!("{}", first_word(Ok(String::from("a b c"))));
    println!("{}", first_word(Err(String::from("no file"))));
}
