fn main() {
    let banned = ["spam", "ads"];
    let mails = vec![String::from("hello"), String::from("spam offer")];
    let mut inbox = Vec::new();
    'mails: for mail in mails {
        for word in banned {
            if mail.contains(word) {
                println!("removed {mail}");
                continue 'mails;
            }
        }
        inbox.push(mail);
    }
    println!("{inbox:?}");
}
