fn main() {
    let mut inbox = vec![String::from("hi"), String::from("spam"), String::from("yo")];
    let mut kept = Vec::new();
    for mail in inbox.drain(..) {
        if mail == "spam" {
            println!("deleting {mail}");
        } else {
            kept.push(mail);
        }
    }
    println!("{} {kept:?}", inbox.len());
}
