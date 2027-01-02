fn repeat(mut s: String) {
    let old = &s;
    s.insert(old.len(), '!');
}

fn shorten(mut v: Vec<usize>) {
    let old = &v;
    v.truncate({
        let n = old.len();
        n
    });
}

fn finish(v: &mut Vec<usize>) {
    let old = &*v;
    (*v).truncate(old.len());
    v.shrink_to_fit();
}

fn both(mut a: Vec<String>, mut b: Vec<String>) -> Vec<String> {
    a.append(&mut b);
    b.clear();
    a
}

fn second(a: &mut Vec<String>, b: &mut Vec<String>) {
    a.append(b);
    b.reserve(a.len());
}

fn immediate(mut s: String) {
    (&mut s).insert({
        let first = 0;
        first
    }, 'x');
}
