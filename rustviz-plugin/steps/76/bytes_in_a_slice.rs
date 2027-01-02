#![allow(unused)]

// Each string starts with at least two ASCII characters.
fn count(mut line: String) {
    let bytes = line[..2].len();
    line.push('!');
    println!("{bytes}");
}

fn written(mut line: String) {
    let bytes = str::len(&line[..2]);
    line.push('!');
    println!("{bytes}");
}
