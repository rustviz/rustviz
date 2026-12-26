// Assignments through a reference can be the last use of the
// reference on this path. The return still leaves its holder.
fn last(mut n: u32) -> u32 {
    let r = &mut n;
    *r += 1;
    n
}

fn one_arm(mut n: u32, b: bool) -> u32 {
    let r = &mut n;
    if b {
        *r = 9;
        return n;
    }
    *r += 3;
    n
}

fn in_loop(mut n: u32) -> u32 {
    let r = &mut n;
    loop {
        if *r > 9 {
            *r = 9;
            break;
        }
        *r += 3;
    }
    n
}

fn two_arms(mut n: u32, b: bool) -> u32 {
    let r = &mut n;
    if b {
        *r = 2;
    } else {
        *r = 1;
    }
    n
}

fn main() {}
