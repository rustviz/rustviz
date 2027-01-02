#![allow(unused)]

fn count(c: bool, mut v: Vec<usize>) -> Vec<usize> {
    if c {
        v.push(v.len());
    } else {
        v.push(0);
    }
    v
}

fn new_word(n: u8, mut v: Vec<String>, word: String) {
    match n {
        1 => v.push(word),
        2 => v.push({
            let count = v.len();
            String::from("next")
        }),
        _ => (),
    }
    let after = v;
}
