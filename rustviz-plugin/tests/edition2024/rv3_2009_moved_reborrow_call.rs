fn push_x(s: &mut String) {
}

fn run(m: &mut String) -> Option<usize> {
    let m2 = &mut *m;
    if m2.len() > 2 {
        let m4 = m2;
        let r = &*m4;
    }
    if m.len() > 2 {
        push_x(m);
    }
    Some(m.len())
}
