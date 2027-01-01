fn old(c: bool, mut points: i32) {
    let the_score = if c { &points } else { &points };
    println!("{the_score}");
    points = 0;
}

fn write(k: u8, mut counter: i32) {
    let num = match k {
        0 => &mut counter,
        1 => &mut counter,
        _ => &mut counter,
    };
    *num += 1;
    counter += 5;
}

fn text(c: bool, name: String) {
    let team = if c { &name } else { &name };
    println!("{team}");
    let moved = name;
}
