fn trim_list(list: &mut Vec<i32>, max: usize) {
    match list.last_mut() {
        Some(last) if *last < 0 => *last = 0,
        Some(last) => *last += 1,
        None => list.push(1),
    }
    if list.len() > max {
        list.truncate(max);
    }
    println!("{list:?}");
}
