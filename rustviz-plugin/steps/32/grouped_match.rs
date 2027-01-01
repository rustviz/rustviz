#![allow(unused)]
fn get(s: String) -> Option<String> { Some(s) }

fn grouped(s: String) {
    (
        match get(s) {
            None => (),
            _ => (),
        }
    )
    ;
    ()
}
