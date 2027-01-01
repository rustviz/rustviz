#![allow(unused)]

fn prefix(mut line: String, stop: usize, show: bool) {
    if show {
        let word = &line[..stop];
        println!("{word}");
    }
    let saved = line;
}
