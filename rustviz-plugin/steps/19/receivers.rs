#![allow(unused)]

fn calculate_length(s: &String) -> usize {
    s.len()
}

fn append(s: &mut String) -> usize {
    s.push('!');
    s.len()
}

fn say(mut text: String) {
    let pen = &mut text;
    let view = &*pen;
    let n = view.len();
    pen.push('?');
    println!("{n} {text}");
}

fn two_ways(text: &String) {
    let a = text.clone();
    let b = (*text).clone();
}

fn longer(v: &mut Vec<usize>) {
    (*v).push(v.len());
    let view = &*v;
    let n = (*view).len();
    v.push(n);
}

fn together(mut v: Vec<usize>) {
    let view = &v;
    v.push(view.len());
}

fn written(mut text: String) {
    let a = (&text).len();
    let b = (&mut text).len();
    (&mut text).push('!');
}

fn address_again(p: &mut String) {
    let a = (&*p).clone();
    (&mut *p).push_str("!");
}
