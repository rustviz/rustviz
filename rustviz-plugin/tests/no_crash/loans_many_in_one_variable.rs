// Many loans in one variable: each of its rows asks for all of them, who has
// each, and until when. (With 60 it took twelve seconds.)
fn main() {
    let a0 = String::new();
    let a1 = String::new();
    let a2 = String::new();
    let a3 = String::new();
    let a4 = String::new();
    let a5 = String::new();
    let a6 = String::new();
    let mut v: Vec<&String> = Vec::new();
    let mut n = 0;
    v.push(&a0);
    if v.len() > 0 { n += v[0].len(); }
    v.push(&a1);
    if v.len() > 1 { n += v[0].len(); }
    v.push(&a2);
    if v.len() > 2 { n += v[0].len(); }
    v.push(&a3);
    if v.len() > 3 { n += v[0].len(); }
    v.push(&a4);
    if v.len() > 4 { n += v[0].len(); }
    v.push(&a5);
    if v.len() > 5 { n += v[0].len(); }
    v.push(&a6);
    if v.len() > 6 { n += v[0].len(); }
    v.push(&a0);
    if v.len() > 7 { n += v[0].len(); }
    v.push(&a1);
    if v.len() > 8 { n += v[0].len(); }
    v.push(&a2);
    if v.len() > 9 { n += v[0].len(); }
    v.push(&a3);
    if v.len() > 10 { n += v[0].len(); }
    v.push(&a4);
    if v.len() > 11 { n += v[0].len(); }
    v.push(&a5);
    if v.len() > 12 { n += v[0].len(); }
    v.push(&a6);
    if v.len() > 13 { n += v[0].len(); }
    v.push(&a0);
    if v.len() > 14 { n += v[0].len(); }
    v.push(&a1);
    if v.len() > 15 { n += v[0].len(); }
    v.push(&a2);
    if v.len() > 16 { n += v[0].len(); }
    v.push(&a3);
    if v.len() > 17 { n += v[0].len(); }
    v.push(&a4);
    if v.len() > 18 { n += v[0].len(); }
    v.push(&a5);
    if v.len() > 19 { n += v[0].len(); }
    v.push(&a6);
    if v.len() > 20 { n += v[0].len(); }
    v.push(&a0);
    if v.len() > 21 { n += v[0].len(); }
    v.push(&a1);
    if v.len() > 22 { n += v[0].len(); }
    v.push(&a2);
    if v.len() > 23 { n += v[0].len(); }
    v.push(&a3);
    if v.len() > 24 { n += v[0].len(); }
    v.push(&a4);
    if v.len() > 25 { n += v[0].len(); }
    v.push(&a5);
    if v.len() > 26 { n += v[0].len(); }
    v.push(&a6);
    if v.len() > 27 { n += v[0].len(); }
    v.push(&a0);
    if v.len() > 28 { n += v[0].len(); }
    v.push(&a1);
    if v.len() > 29 { n += v[0].len(); }
    v.push(&a2);
    if v.len() > 30 { n += v[0].len(); }
    v.push(&a3);
    if v.len() > 31 { n += v[0].len(); }
    v.push(&a4);
    if v.len() > 32 { n += v[0].len(); }
    v.push(&a5);
    if v.len() > 33 { n += v[0].len(); }
    v.push(&a6);
    if v.len() > 34 { n += v[0].len(); }
    v.push(&a0);
    if v.len() > 35 { n += v[0].len(); }
    v.push(&a1);
    if v.len() > 36 { n += v[0].len(); }
    v.push(&a2);
    if v.len() > 37 { n += v[0].len(); }
    v.push(&a3);
    if v.len() > 38 { n += v[0].len(); }
    v.push(&a4);
    if v.len() > 39 { n += v[0].len(); }
    println!("{n}");
}
