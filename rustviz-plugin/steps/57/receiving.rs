#![allow(unused)]

fn longer(a: &String, b: &String) -> String {
    if a.len() > b.len() {
        a.clone()
    } else {
        b.clone()
    }
}

fn extend(mut name: String, shout: bool) {
    let before = &name;
    if shout {
        let copy = before.clone();
        name.push('!');
    } else {
        let size = before.len();
    }
    name.push('?');
}

fn each(line: &mut String, xs: &Vec<usize>) {
    match xs.len() {
        0 => line.push('0'),
        _ => line.push('x'),
    }
}

fn waiting(mut text: String, short: bool) {
    if short {
        let r = &text;
        let copy = r.clone();
        append(&mut text, { let n = copy.len(); n });
    }
    say({ let q = &text; q });
}

fn append(text: &mut String, count: usize) {}
fn say(text: &String) {}
