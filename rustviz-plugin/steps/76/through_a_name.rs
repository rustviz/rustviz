#![allow(unused)]

fn update(mut title: String) {
    let pen = &mut title;
    let short = pen.trim();
    println!("{short}");
    pen.push('!');
    println!("{title}");
}

// The list has at least one item.
fn keep(mut scores: Vec<i32>) {
    let list = &mut scores;
    let first = &list[0];
    println!("{first}");
    scores.push(1);
}

fn by_name(mut note: String) {
    let pen = &mut note;
    let full = &pen[..];
    println!("{full}");
    note.push('.');
}
