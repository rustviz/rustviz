struct P { x: String, y: String }
fn f(p: P, take: bool) {
    if take { drop(p.x); }
    let _n = p.y.len();
    drop(p.y);
}
