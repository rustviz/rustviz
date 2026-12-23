fn inspect(rows: [(u8, String); 2]) -> (u8, String) {
    match rows {
        [(lvl @ 1..=3, msg), (_, _)] => (lvl, msg),
        [(lvl, _), (_, ref msg)] => (lvl, msg.clone()),
    }
}
fn main() {
    let _ = inspect([(2, String::from("warn")), (9, String::from("err"))]);
}
