#![allow(unused)]

// The list has at least two entries.
fn item(v: &Vec<i32>, n: i32) -> &i32 {
    match n {
        0 => &v[0],
        _ => &v[1],
    }
}

fn nested(v: &Vec<i32>, n: i32, first: bool) -> &i32 {
    if first {
        &v[0]
    } else {
        match n {
            0 => &v[0],
            _ => &v[1],
        }
    }
}
