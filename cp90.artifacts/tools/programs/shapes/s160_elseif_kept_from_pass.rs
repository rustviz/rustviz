fn walk(steps: &[char]) -> i32 {
    let mut place = 0;
    let mut path = Vec::new();
    for step in steps {
        if *step == 'r' {
            place += 1;
        } else if *step == 'l' {
            place -= 1;
        }
        path.push(place);
    }
    println!("{path:?}");
    place
}
