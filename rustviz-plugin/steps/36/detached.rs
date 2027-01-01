#![allow(unused)]
fn change(s: &mut String) -> Option<String> { None }

fn separate(mut s: String) {
    let old = &s;
    match change(&mut s) {
        None => {},
        _ => {},
    }
    ;
    let saved = s;
}

fn grouped(mut s: String) {
    let old = &s;
    (
        match change(&mut s) {
            None => {},
            _ => {},
        }
    )
    ;
    let saved = s;
}
