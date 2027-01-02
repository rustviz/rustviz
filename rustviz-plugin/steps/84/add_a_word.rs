#![allow(unused)]

fn add(mut note: String, long: bool) {
    note.push_str(if long {
        let n = note.len();
        println!("{n}");
        " tomorrow"
    } else {
        " soon"
    });
    println!("{note}");
}
