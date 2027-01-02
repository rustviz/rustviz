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
    p.new.push(size(all) + new.len());
    let n = old.len();
}

fn later(mut p: Inbox) {
    let show = &mut p.old;
    p.new.push({
        let view = &p.new;
        view.len()
    });
    show.push(2);
}

fn same(mut p: Inbox) {
    p.new.push(p.new.len());
}

fn blocked(mut p: Inbox) {
    let all = &p;
    let old = &p.old;
    p.new.push(
        p.old.len()
    );
    let n = old.len();
}

fn first(mut p: Inbox) {
    let new = &mut p.new;
    let n = p.old.len();
    let old = &mut p.old;
    p.new.push(n);
    old.push(0);
}

fn saved(a: &mut Vec<usize>, b: ()) {}

fn still(mut p: Inbox) {
    saved(&mut p.old, p.new.push(3));
}

fn reinstall(mut p: Inbox, replacement: Vec<usize>) {
    p.new = replacement;
    let all = &p;
    p.new.push(size(all));
}
