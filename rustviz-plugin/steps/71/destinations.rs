#![allow(unused)]

struct Counts {
    left: u32,
    right: u32,
}

fn columns(mut a: Counts, b: Counts) {
    a.left = b.right;
    let x = a.left;
}

fn single(mut p: Counts) {
    p.left = p.right;
    p.right = p.right;
}

fn split(mut p: Counts) {
    let s = &p.left;
    p.right = p.left;
    let t = s;
}

fn turn(mut p: Counts) {
    let r = &p.right;
    p.left = *r;
    p.right = *r;
}

fn direction(mut a: Counts, b: Counts) {
    a.right = b.left;
    let mut c = b;
    c.left = a.right;
    a.left = c.right;
}

fn same(mut p: Counts) {
    let r = &mut p;
    p.left = p.right;
    let n = p.left;
}

fn name(mut p: Counts) {
    let r = &p.left;
    p.left = 30;
    let n = 1;
}

fn lines(mut p: Counts) {
    p
        .left
        = p
            .right;
    (p).right
        += p.left;
}

struct Word { text: String }

fn both(mut a: Word, b: Word) {
    a.text = b.text;
}

fn one_word(mut a: Word) {
    a.text = a.text;
}

fn a_hole(mut a: Word, new: String) -> Word {
    let prev = a.text;
    a.text = new;
    a
}

struct Note { words: (String, String), title: String }

fn both_strings(mut n: Note, x: String, y: String) {
    n.words = (x, y);
}

fn mixed(mut n: Note, x: String) {
    n.words = (n.title, x);
}

fn literal(mut n: Note) -> Note {
    n.title = String::from("hi");
    n
}

fn words(mut n: Note, s: String) -> Note {
    let p = n.words;
    n.words = (s, String::new());
    n
}

struct Pair { name: Word, title: Word }
fn child(mut p: Pair, s: String) {
    p.name = Word { text: s };
}

fn into_child(mut p: Pair, s: String) {
    let word = p.name;
    p.name = Word { text: s };
}
