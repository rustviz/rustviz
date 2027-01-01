#![allow(unused)]

fn fill(mut boxful: Option<String>, gift: String) -> Option<String> {
    let place = &mut boxful;
    *place = Some(gift);
    boxful
}

fn pair(place: &mut (i32, String), n: i32) {
    *place = (n, String::new());
}

fn clear(place: &mut Vec<String>) {
    *place = vec![];
}

fn give(r: &mut String) -> String {
    r.push('!');
    String::new()
}

fn reset(mut s: String) {
    let r = &mut s;
    *r = give(r);
}

fn inherit(old: &mut String, gift: String) {
    let current = old;
    *current = gift;
}
