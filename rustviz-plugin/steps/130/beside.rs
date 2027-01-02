#![allow(unused)]
struct Pair {
    left: String,
    right: String,
}
fn read(s: &String) {}
fn number(n: i32) {}
fn send(s: String) {}

fn same_name(mut p: Pair, opt: Option<String>) {
    read(&p.left);
    match opt {
        Some(p) => {
            read(&p);
            let p = 0;
            number(p);
        }
        None => {
            p.left.clear();
        }
    }
    send(p.right);
}

fn still_needed(mut p: Pair, opt: Option<i32>) {
    let r = &p.left;
    if let Some(p) = opt {
        number(p);
    } else {
        p.right.push('!');
    }
    read(r);
}

fn becomes_a_field(p: Pair) {
    let Pair { left: p, right } = p;
    read(&p);
    send(right);
}
