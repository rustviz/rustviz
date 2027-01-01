#![allow(unused)]

fn title<'a>(short: &'a str, long: &'a str) -> &'a str {
    short
}

fn main() {
    let day = String::from("  Friday ");
    let month = String::from("June");
    let heading = title(day.trim(), &month[..]);
    let line = heading;
    println!("{line}");
    let first = day;
    let second = month;
}
