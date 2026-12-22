fn main() {
    let mut pending = Some(String::from("letter"));
    for day in 1..4 {
        if day > 1
            && let Some(mail) = pending.take()
        {
            println!("day {day}: sent {mail}");
            if mail.len() > 10 {
                pending = Some(mail);
            }
        } else {
            println!("day {day}: nothing");
        }
    }
    println!("{pending:?}");
}
