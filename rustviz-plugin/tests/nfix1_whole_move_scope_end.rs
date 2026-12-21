// nfix1: a place moved whole drops nothing because of that move, not because
// of a part moved (and refilled) earlier.
pub struct Record {
    pub name: String,
    pub body: String,
}

fn consume_record(r: Record) -> usize {
    r.name.len() + r.body.len()
}

pub fn reinit_then_move(mut rec: Record) -> (String, usize) {
    let old_name = rec.name;
    rec.name = String::from("replaced");
    let total = consume_record(rec);
    (old_name, total)
}

pub fn reinit_then_maybe_move(mut rec: Record, c: bool) -> (String, usize) {
    let old_name = rec.name;
    rec.name = String::from("replaced");
    let mut total = 0;
    if c {
        total = consume_record(rec);
    }
    (old_name, total)
}

pub fn partial_only(rec: Record) -> String {
    let n = rec.name;
    n
}
