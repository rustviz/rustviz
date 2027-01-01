#![allow(unused)]

struct Entry {
    title: String,
    views: usize,
}

struct Blog {
    post: Entry,
    name: String,
}

fn viewed(post: Entry) {
    let r = &post;
    let n = &r.views;
    let count = *n;
    let old = post;
}

fn title(post: &Entry) -> usize {
    let name = &(*post).title;
    name.len()
}

fn read(a: &String, b: usize) {
    println!("{a} {b}");
}

fn two_readers(blog: Blog) {
    let r = &blog.post;
    read(&r.title, {
        let n = r.views;
        n + 1
    });
    let title = blog.name;
}

fn print(blog: Blog) {
    let r = &blog.post;
    println!("{} {} {}", r.title, r.title.len(), r.views);
}

fn print_mut(blog: &mut Blog) {
    let r = &mut blog.post;
    println!("{} {} {}", r.title, r.title.len(), r.views);
}
