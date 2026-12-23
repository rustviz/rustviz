fn run(a: bool, b: bool, mut v: Box<[String]>) {
    for x in &mut *v {
        if !b {
            x.truncate(1);
            continue;
        }
        x.push('c');
    }
    drop(v);
}
