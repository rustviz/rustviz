#![allow(unused)]

fn score(lucky: bool, mut n: i32) {
    let p = &mut n;
    if lucky {
        *p += 5;
        n += 1;
    }
    let total = n * 2;
    println!("{total}");
}

fn maybe(c: bool, mut n: i32) {
    let l;
    if c {
        l = &mut n;
    }
    let k = n + 1;
}

fn separate(c: bool, mut n: i32, mut k: i32, mut sum: i32) {
    let left;
    let right;
    if c {
        left = &mut n;
        *left += 1;
    } else {
        right = &mut k;
        *right += 1;
    }
    sum += n + k + n;
}

fn plain(c: bool, n: i32) {
    if c {}
    let k = n + 1;
}
