struct Ticket {
    title: String,
    owner: String,
}

fn handle(t: Ticket, abort_early: bool) -> String {
    let title = t.title;
    for step in 0..2 {
        let owner_ref = &t.owner;
        if abort_early && step == 0 {
            return format!("{}: {}", owner_ref, title);
        }
    }
    format!("done {} ({})", title, t.owner)
}

fn main() {
    let t = Ticket {
        title: String::from("Fix"),
        owner: String::from("Sam"),
    };
    let out = handle(t, false);
    println!("{}", out);
}
