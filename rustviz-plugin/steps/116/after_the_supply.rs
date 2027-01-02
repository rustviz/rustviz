#![allow(unused)]

fn assign(c: bool, mut s: String) {
    let mut k = 1;
    println!("{k}");
    k = if c {
        let r = &mut s;
        r.push('!');
        2
    } else {
        3
    };
    println!("{k} {s}");
}

fn through(i: i32, mut s: String) {
    let mut k = 1;
    let p = &mut k;
    *p = match i {
        0 => {
            let j = &mut s;
            let g = &mut *j;
            g.push('!');
            j.push('.');
            2
        }
        _ => 3,
    };
    println!("{k} {s}");
}
