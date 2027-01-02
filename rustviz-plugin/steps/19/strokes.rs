#![allow(unused)]

fn together(mut n: i32) {
    let r = &n; let old = *r; n += 1; let now = n;
}

fn after_the_brace(mut x: i32) {
    let r: &i32;
    { let y = x; r = &y; } x = 1;
}

fn both(mut s: String) {
    let r = &s; s.push_str("!"); let t = s;
}

fn same_cut(count: i32) -> i32 {
    (); (); count
}

fn shadow(mut n: i32) {
    { let n = 1; let m = n; } n += 1;
}

fn add(a: &mut i32, n: i32) {
    *a += n;
}

fn waiting(mut x: i32) {
    add(&mut x, { let t = 2; t });
}

fn keep(s: String) -> String { s }

fn replacement(mut name: String) {
    name = keep(name);
}

fn pass(s: String, n: i32) -> String { s }

fn before_the_result(x: String) {
    let y = keep(pass(x, { (); (); 1 }));
    let z = pass(String::new(), { {} 1 });
}
