struct Packet { name: String, r#type: String }
struct Bundle { packet: Packet, bytes: Vec<i32> }

fn siblings(b: Box<(String, String, String)>) {
    drop(b.1);
    /* two */
}

fn one(p: Packet) {
    drop(p.name);
    /* one */
}

fn inside(rec: Bundle) {
    drop(rec.packet.name);
    /* inside */
}

fn partial_or_all(b: Box<(String, String, String)>, which: u8) {
    match which {
        1 => { drop(b.0); /* rest */ }
        2 => { drop(*b); /* empty */ }
        _ => { /* all */ }
    }
    /* join */
}

fn split_by_jump(b: Box<(String, String, String)>, flag: bool) -> String {
    if flag { return b.0; }
    b.2
}

fn on_column(p: Packet) {
    drop(p.name);
    let _ = p.r#type.len();
}
