// shape: loops: a `rustviz: hide` function, then continue / break in a for loop.
// Found by crtri (probes/src/p26_hide_lines.rs).
// rustviz: hide
fn helper() -> i32 {
    1
}

fn main() {
    let v = vec![String::from("a")];
    for s in v {
        if s.len() > 3 { continue; }
        let t = s;
        if t.len() > 5 { break; }
    }
}
