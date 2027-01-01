fn points(team: char, mut red: i32, mut blue: i32) {
    let score = match team {
        'r' => &mut red,
        'b' => &mut blue,
        _ => &mut red,
    };
    *score += 3;
    println!("{red} {blue}");
}
