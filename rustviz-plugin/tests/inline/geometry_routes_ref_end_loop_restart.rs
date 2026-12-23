pub fn f(mut x: Vec<i32>, mut y: Vec<i32>, n: usize) {
    let mut r = &mut x;
    for i in 0..n {
        r.push(1);
        if i % 2 == 0 {
            r = &mut y;
            continue;
        }
        x.push(0);
        r = &mut x;
    }
    r.clear();
}
