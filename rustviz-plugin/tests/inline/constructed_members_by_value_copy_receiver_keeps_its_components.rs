struct Noncopy { x: u16 }
fn f() {
    let nc = Box::new(Noncopy { x: 3 });
    let cp = Box::new((9, 8));
    drop(nc);
    drop(cp);
}
