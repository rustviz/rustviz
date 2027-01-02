#![allow(unused)]

fn page(s: &String) -> &String { s }

fn read(first: bool, front: String, back: String) {
    let text = page(if first {
        &front
    } else {
        page(&back)
    });
    println!("{text}");
}

fn look(first: bool, front: &String, back: &String) {
    page(if first { front } else { back });
}
