#![allow(unused)]

fn show(first: &String, second: &String) {
    println!("{first} {second}");
}

fn read(title: String, verse: String, repeat: bool) {
    show(&title, if repeat {
        &title
    } else {
        &verse
    });
    println!("{title}");
}
