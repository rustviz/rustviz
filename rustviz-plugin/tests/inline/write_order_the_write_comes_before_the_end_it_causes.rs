pub fn last_write(flag: bool) -> (i32, i32) {
    let mut a = 1;
    let mut b = 2;
    let r = &mut a;
    if flag {
        *r = 3;
    }
    let q = &mut b;
    *q = 4;
    (a, b)
}

pub fn read_and_write(mut x: i32, mut y: i32) -> i32 {
    let p = &mut x;
    let s = &y;
    *p = *s;
    y += 1;
    x + y
}
