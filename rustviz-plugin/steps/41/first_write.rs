fn use_number(a: &i32) {}

fn change(c: bool, mut points: i32) {
    let before = &points;
    if c {
        points = 2;
    } else {
        use_number(before);
    }
}

fn after(c: bool, mut points: i32) {
    let before = &points;
    if c {
        use_number(before);
    }
    points = 2;
}

fn several(turn: u8, mut points: i32) {
    let a = &points;
    let b = &points;
    match turn {
        0 => use_number(a),
        1 => use_number(b),
        _ => {
            points = 2;
        }
    }
}
