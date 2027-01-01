#![allow(unused)]

fn two(c: bool, d: bool) {
    let n = if c { 1 } else { 2 }; let m = if d { 3 } else { 4 };
}

fn three(c: bool) {
    let n = if c { if c { 1 } else { 2 } } else { 3 };
}
