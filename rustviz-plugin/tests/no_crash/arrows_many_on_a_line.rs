//! Many arrows end on one line, among them those of temporary values that
//! live as long as the references to them.
fn temp() -> (String, i32) {
    (String::from("Hello"), 1)
}

fn main() {
    let a = &temp();
    let b = [(&temp(),)];
    let c = &temp().0;
    let d = &temp().0[..];
    let e = &(*temp().0)[..];
    let f = if a.1 == 1 { &temp() } else { &temp() };
    let g = &temp();
    let h = match temp() {
        owned => &{ owned },
    };
    println!("{a:?} {b:?} {c:?} {d:?} {e:?} {f:?} {g:?} {h:?}");
}
