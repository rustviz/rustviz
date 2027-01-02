#![allow(unused)]

struct Chapter {
    title: String,
    pages: u32,
}

fn read(title: &String) {}
fn send(title: String) {}
fn print_count(n: &u32) {}

fn receipt(n: u32) {
    let count = match n {
        ref first @ 1 => first,
        ref other => other,
    };
    print_count(count);
}

fn exact(n: u32) {
    if let n @ 0 = n {
        let n = n;
        print_count(&n);
    } else {
        print_count(&n);
    }
}

fn renamed(title: String) -> String {
    match title {
        word => word,
    }
}

fn open(chapter: Chapter) {
    match chapter {
        Chapter { title, pages } => {
            let local = String::new();
            read(&title);
            print_count(&pages);
        }
    }
}

fn together(title: String, ready: bool) {
    match title {
        word => if ready { send(word) },
    }
}

fn declined(ready: bool, chapter: Chapter) {
    if ready {
        match chapter {
            Chapter { title, .. } => send(title),
        }
    }
}

fn sequence(n: u32, ready: bool) {
    match n {
        0 => (),
        value => if ready { print_count(&value) },
    }
}

fn caption(mut n: i32) -> &'static str {
    match n {
        ref mut one @ 1 => "one",
        ref mut other => "more",
    }
}
