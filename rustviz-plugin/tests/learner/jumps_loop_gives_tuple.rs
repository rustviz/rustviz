fn main() {
    let mut line = String::from("go");
    let mut rounds = 0;
    let (text, count) = loop {
        rounds += 1;
        line.push('!');
        if line.len() >= 5 {
            break (line, rounds);
        }
    };
    println!("{text} took {count}");
    line = String::from("ready");
    println!("{line}");
}
