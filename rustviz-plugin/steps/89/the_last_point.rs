#![allow(unused)]

fn winner<'a>(a: &'a mut i32, b: &'a mut i32) -> &'a mut i32 {
    if *a > *b { a } else { b }
}

fn play(mut home: i32, mut away: i32) {
    let p = winner(&mut home, &mut away);
    *p += 1;
    println!("{home} {away}");
}
