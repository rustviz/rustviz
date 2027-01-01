#![allow(unused)]

fn show(t: &str) {
    println!("{t}");
}

fn part(line: String, choice: i32) {
    match choice {
        0 => show(&line[0..1]),
        1 => show(&line[1..]),
        _ => show(&line[..]),
    }
    let saved = line;
}
