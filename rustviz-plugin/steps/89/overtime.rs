#![allow(unused)]

fn side<'a>(flag: bool, a: &'a mut i32, b: &'a mut i32) -> &'a mut i32 {
    if flag { a } else { b }
}

fn later(flag: bool, mut home: i32, mut away: i32) {
    let r;
    {
        let p = side(flag, &mut home, &mut away);
        r = &*p;
    }
    let score = *r;
    home = 0;
    away = 0;
}

fn passing(flag: bool, mut home: i32, mut away: i32) {
    let q;
    {
        let p = side(flag, &mut home, &mut away);
        q = p;
    }
    *q = 10;
}
