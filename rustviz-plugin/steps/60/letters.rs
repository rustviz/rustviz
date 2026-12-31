struct Letter {
    name: String,
    note: String,
}

fn keep_name(mut p: Letter) {
    let r = &p.name;
    let n = p.note;
    let q = r;
}

fn open(p: Letter) {
    let Letter { name, .. } = p;
}

fn take_both(p: Letter) {
    let n = p.note;
    let Letter { name, .. } = p;
}

fn unopened(mut p: Letter) {
}

fn one_line(p: Letter) { let n = p.name; }

fn last_copy(mut p: Letter) {
    let r = &p.name;
    let s = r;
    let t = r;
    let u = s;
    let n = p.name;
}

fn borrow_twice(mut p: Letter) {
    let first = &p.note;
    let second = &p.note;
    let first_copy = first;
    let name = p.name;
    let second_copy = second;
}

fn closed(mut p: Letter) {}
