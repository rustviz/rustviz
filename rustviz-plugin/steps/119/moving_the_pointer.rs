#![allow(unused)]

fn view(text: &String) -> &str {
    text.as_str()
}

fn pointer(mut a: String) {
    let m = &mut a;
    let t = m.as_str();
    let k = m;
}

fn referent(mut a: String) {
    let m = &mut a;
    let t = m.as_str();
    *m = String::new();
}

fn original(mut a: String) {
    let m = &mut a;
    let t = m.as_str();
    let k = a;
}

fn rebound(mut a: String, mut b: String) {
    let mut m = &mut a;
    let t = view(&*m);
    m = &mut b;
    m.push('!');
    println!("{t}");
}

fn maybe(mut a: String, mut b: String, c: bool) {
    let m = &mut a;
    let t = &m[..1];
    let k = if c { m } else { &mut b };
}

fn either(mut a: String, c: bool) {
    let m = &mut a;
    let t = view(&*m);
    if c {
        let k = m;
    } else {
        *m = String::new();
    }
}

fn longer<'a>(one: &'a String, two: &'a String) -> &'a String {
    if one.len() < two.len() { two } else { one }
}

fn several(mut a: String, b: String) {
    let m = &mut a;
    let t = longer(&*m, &b);
    let k = m;
}
