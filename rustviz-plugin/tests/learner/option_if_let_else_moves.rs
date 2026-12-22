fn main() {
    let gift = Some(String::from("book"));
    let backup = String::from("card");
    let sent = if let Some(item) = gift {
        println!("backup was {backup}");
        item
    } else {
        backup
    };
    println!("sent {sent}");
}
