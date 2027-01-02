#![allow(unused)]

fn choose_a_title(ready: bool, mut red: String, mut blue: String) {
    let day = vec![&red];
    let night = vec![&blue];
    let first = day[0];
    let second = night[0];
    let title = if ready {
        let book = first;
        book
    } else {
        let book = second;
        book
    };
    println!("{title}");
}

fn choose_a_shelf(ready: bool, mut red: String, mut blue: String) {
    let day = vec![&red];
    let night = vec![&blue];
    let title = if ready && !red.is_empty() {
        let first = day[0];
        first
    } else {
        let second = night[0];
        second
    };
    println!("{title}");
}

fn the_same_shelf(ready: bool, mut red: String, mut blue: String) {
    let books = vec![&red, &blue];
    let title = if ready || blue.is_empty() {
        let first = books[0];
        first
    } else {
        let second = books[1];
        second
    };
    println!("{title}");
}

fn read(title: &String) -> bool {
    !title.is_empty()
}

fn last_read(ready: bool, red: String, blue: String) {
    let books = vec![&red, &blue];
    let title = books[0];
    if ready && !title.is_empty() {
        let book = red;
        println!("{book}");
    } else if read(title) {
        println!("{blue}");
    }
}
