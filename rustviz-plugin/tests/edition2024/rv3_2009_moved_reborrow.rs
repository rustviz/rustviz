fn run(m: &mut String) -> Option<usize> {
    let m2 = &mut *m;
    if m2.len() > 2 {
        let m4 = m2;
        let r = &*m4;
    }
    Some(m.len())
}
