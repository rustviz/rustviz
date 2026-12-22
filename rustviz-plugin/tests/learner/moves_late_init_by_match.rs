fn main() {
    let level = 2;
    let title;
    let bonus;
    match level {
        1 => {
            title = String::from("novice");
            bonus = 0;
        }
        2 | 3 => {
            title = String::from("expert");
            bonus = 10;
        }
        _ => {
            title = String::from("master");
            bonus = 50;
        }
    }
    println!("{title} gets {bonus}");
}
