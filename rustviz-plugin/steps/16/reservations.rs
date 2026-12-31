#![allow(unused)]

fn count(mut values: Vec<usize>) -> Vec<usize> {
    values.push(values.len());
    values
}

fn leave_space(mut words: Vec<String>, text: String) {
    words.push(text);
    words.push({
        let n = words.len();
        String::from("last")
    });
}

fn prepare(mut s: String) {
    let old = &s;
    s.push_str({
        let copy = old;
        "!"
    });
    let now = &s;
}

fn suffix(s: &mut String, word: &str) {
    s.push_str(word);
}

fn immediate(mut s: String) {
    suffix(&mut s, {
        let n = 1;
        "!"
    });
}

fn through(mut r: &mut String) {
    suffix(r, {
        let n = r.len();
        "!"
    });
    r.push_str("?");
}

fn snapshot(mut words: Vec<String>) {
    let view = &words;
    words.push({
        let line = format!("{view:?}");
        line
    });
    words.push(format!("{words:?}"));
}
