#![allow(unused)]

struct Inbox {
    old: Vec<usize>,
    new: Vec<usize>,
}

fn size(p: &Inbox) -> usize { 1 }

fn waiting(mut p: Inbox) {
    let all = &p;
    let old = &p.old;
    let new = &p.new;
    p.new.push(size(all) + new.len() + old.len());
    let n = old.len();
}
