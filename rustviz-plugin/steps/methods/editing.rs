fn edit(mut s: String) -> bool {
    s.clear();
    s.insert(0, 'x');
    s.is_empty()
}

fn shorten(mut v: Vec<String>) -> usize {
    v.truncate(2);
    v.len()
}

fn join(s: &mut String, word: &str) {
    s.insert_str(0, word);
    s.push('!');
}

fn save(mut v: Vec<String>, title: String) -> Vec<String> {
    v.insert(0, title);
    v
}

fn left(mut s: String) -> String {
    let n = s.len();
    s = s.split_off(n);
    s
}

fn room(v: &Vec<String>) -> usize {
    let n = v.capacity();
    n - v.len()
}
