struct Counter {
    n: usize,
}
fn main() {
    let mut c = Counter { n: 0 };
    for i in 0..3 {
        let out = &mut c;
        let n = &mut out.n;
        *n = i;
        if i == 1 {
            break;
        }
    }
    assert_eq!(c.n, 1);
    let mut score = 0;
    let x = &mut score;
    *x = 0;
    assert_eq!(score, 0);
}
