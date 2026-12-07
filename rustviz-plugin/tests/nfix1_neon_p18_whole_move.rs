// nfix1 (Neon red team, p18 as written): `rec.name` is moved, refilled,
// then `rec` is moved whole: that move is why nothing is dropped.
pub struct Record {
    pub name: String,
    pub body: String,
}

fn consume_record(r: Record) -> usize {
    r.name.len() + r.body.len()
}

pub fn partial_move_and_reinit(mut rec: Record) -> (String, usize) {
    let old_name = rec.name;
    rec.body.push_str("!");
    rec.name = String::from("replaced");
    let total = consume_record(rec);
    (old_name, total)
}
