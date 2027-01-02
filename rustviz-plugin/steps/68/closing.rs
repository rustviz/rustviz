#![allow(unused)]
fn sibling(c: bool, mut a: i32, mut b: i32) {
    let left = &mut a;
    let x;
    {
        let p = if c { &mut *left } else { &mut b };
        x = &*p;
    }
    let n = *x;
    *left += 1;
}

fn separate(c: bool, mut a: i32, mut b: i32, mut t: i32) {
    let outer;
    let x;
    {
        let p;
        if c {
            outer = &mut a;
            p = &mut *outer;
        } else {
            outer = &mut t;
            p = &mut b;
        }
        x = &*p;
    }
    let n = *x;
    *outer += 1;
}

fn actual(c: bool, mut a: i32, b: i32) {
    let x;
    {
        let p;
        if c {
            p = &mut a;
            x = &*p;
        } else {
            x = &b;
        }
    }
    let n = *x;
}

fn incoming(c: bool, a: &mut i32, b: &mut i32) {
    let x;
    let y;
    {
        let p = if c { a } else { b };
        x = &*p;
        y = x;
    }
    let n = *x + *y;
}

fn move_on(c: bool, mut a: i32) {
    let x;
    {
        let p = &mut a;
        if c {
            x = &mut *p;
        } else {
            x = p;
        }
    }
    *x += 2;
}

fn upstream(c: bool, mut a: i32, mut b: i32) {
    let left = &mut a;
    let right = &mut b;
    let x;
    {
        let p = if c { &mut *left } else { &mut *right };
        x = &mut *p;
    }
    *x += 1;
    *left += 1;
    *right += 1;
}

fn read(s: &i32) {}

fn waiting(c: bool, mut a: i32, mut b: i32) {
    let next = if c { &mut a } else { &mut b };
    let x;
    read({
        let p = next;
        x = &*p;
        &*p
    });
    let n = *x;
}

fn either_way(c: bool, mut a: i32) {
    let left = &mut a;
    let x;
    {
        let p;
        if c {
            p = &mut *left;
            x = &*p;
        } else {
            x = &*left;
        }
    }
    let n = *x;
    *left += 1;
}

fn inspect(c: bool, mut a: i32, mut b: i32) {
    let x = if c {
        let p = &mut a;
        &*p
    } else {
        let q = &mut b;
        &*q
    };
    a += 1;
    b += 2;
}

fn inspect_mut(mut a: i32, mut b: i32) {
    let x: &mut i32 = if false {
        let p = &mut a;
        &mut *p
    } else {
        let q = &mut b;
        &mut *q
    };
    a += 1;
    b += 2;
}
