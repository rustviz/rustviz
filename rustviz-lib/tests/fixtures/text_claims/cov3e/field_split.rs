struct Pair {
    a: i32,
    b: i32,
}
fn main() {
    let mut pair = Pair { a: 9, b: 4 };
    let all = &mut pair;
    let field = &mut all.a;
    let sib = &mut all.b;
    *field = 9;
    *sib = 8;
    assert_eq!((pair.a, pair.b), (9, 8));
    let mut score = 9;
    let r = &mut score;
    let old = *r;
    *r = 9;
    assert_eq!(old, score);
}
