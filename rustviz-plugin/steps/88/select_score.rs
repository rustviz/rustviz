#![allow(unused)]

fn select<'a>(n: i32, red: &'a mut i32, blue: &'a mut i32) -> &'a mut i32 {
    match n {
        0 => &mut *red,
        _ => &mut *blue,
    }
}

fn first<'a>(red: &'a mut i32, blue: &'a mut i32) -> &'a mut i32 {
    red
}
