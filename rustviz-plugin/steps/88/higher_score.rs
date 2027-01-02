#![allow(unused)]

fn bigger<'a>(a: &'a mut i32, b: &'a mut i32) -> &'a mut i32 {
    if *a > *b { a } else { b }
}

fn smaller<'a>(a: &'a mut i32, b: &'a mut i32) -> &'a mut i32 {
    if *a < *b {
        &mut *a
    } else {
        &mut *b
    }
}
