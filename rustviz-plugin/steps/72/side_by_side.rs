#![allow(unused, unused_parens)]

struct Pair {
    left: usize,
    right: usize,
}

fn two(a: &mut usize, b: &mut usize) {
    *a += *b;
}

fn side_by_side(mut p: Pair) -> usize {
    let r = &mut p.right;
    two(&mut p.left, r);
    p.left + p.right
}

fn direct(mut p: Pair) {
    two(&mut p.left, &mut p.right);
}

fn split(mut p: Pair) -> usize {
    let right = &mut p.right;
    let left = &mut p.left;
    *right = 2;
    *left += *right;
    p.left
}

fn grouped(mut p: Pair) {
    let r = & /* type */ mut ((p).left);
    let s = &mut (p).right;
    *s = *r;
}

fn total(a: &usize) -> usize { *a }

fn weaken(mut p: Pair) {
    let n = total(&mut p.right);
    let l: &usize = &mut p.left;
    let x = *l;
}

fn unrelated(mut p: Pair) -> usize {
    p.left + {
        let n = &mut p.right;
        *n
    }
}

fn renewed(mut p: Pair) -> usize {
    let r = &mut p.right;
    let v = &mut p.left;
    *v += 1;
    let x = p.left;
    *r
}
