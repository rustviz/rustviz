#![allow(unused)]

fn print(line: &mut String, margins: bool) {
    let text = if margins {
        line.as_str()
    } else {
        line.trim()
    };
    println!("{text}");
    line.push('.');
}
