#![allow(unused)]

fn title<'a>(day: &'a str, month: &'a str) -> &'a str {
    day
}

fn calendar(day: String, month: String, n: u8) {
    let heading = title(day.trim(), &month[..]);
    match n {
        0 => println!("{heading}"),
        1 => (),
        _ => println!("{heading}"),
    }
    let first = day;
    let second = month;
}
