fn points(team: char, mut red: i32, mut blue: i32) {
    let score = match team {
        'b' => &mut blue,
        'r' => &mut red,
        _ => &mut blue,
    };
    *score += 3;
    println!("{red} {blue}");
}

fn three(k: u8, mut old: i32, mut new: i32, mut extra: i32) {
    let p = match k {
        0 => &mut new,
        1 => &mut extra,
        _ => &mut old,
    };
    *p += 1;
    println!("{new} {extra} {old}");
}

fn separate(c: bool, d: bool, mut a: i32, mut b: i32) {
    let p = if c { &mut a } else { &mut b };
    *p += 1;
    if d { println!("{a}"); } else { println!("{b}"); }
}

fn retained(c: bool, mut left: i32, mut right: i32) {
    let q;
    {
        let p = if c { &mut right } else { &mut left };
        q = &mut *p;
    }
    *q = 3;
}
