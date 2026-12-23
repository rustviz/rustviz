// combo: guard + disjoint_fields: a guard reading one field via ref allows the arm body to mutably borrow a disjoint field of the same struct
struct Record {
    key: String,
    val: String,
}

fn update(mut rec: Record) -> Record {
    match rec {
        Record { ref key, ref mut val } if key.starts_with('k') => {
            val.push_str(key);
        }
        _ => {}
    }
    rec
}

fn main() {
    let _ = update(Record { key: String::from("k1"), val: String::from("v") });
}
