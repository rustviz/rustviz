fn run(a: bool, mut v: Box<[String]>) {
    for x in &mut *v {
        if a {
            x.truncate(1);
            break;
        }
        x.truncate(1);
    }
    drop(v);
}
