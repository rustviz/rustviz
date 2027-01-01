#![allow(unused)]

fn move_pointer(mut s: String) -> String {
    let r = &mut s;
    let q = r;
    q.push_str("!");
    s
}

fn lend_again(mut s: String) -> String {
    let r = &mut s;
    let q: &mut String = r;
    q.push_str("!");
    r.push_str("?");
    s
}

fn spell_it_out(mut s: String) -> String {
    let r = &mut s;
    let q = &mut *r;
    q.push_str("!");
    r.push_str("?");
    s
}

fn pass_along(r: &mut Vec<usize>) {
    let q = r;
    q.push(q.len());
}

fn last_use(mut x: i32) {
    let r = &mut x;
    r;
    let n = x;
}
