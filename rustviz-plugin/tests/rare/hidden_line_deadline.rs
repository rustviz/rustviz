// The file and panel count different rows. "Until L7, you can read
// s but not change or move it." The end stands on the visible use.
fn read(_: &String) {} // rustviz: hide
fn main() {
    let s = String::new();
    let r = &s;
    let _ = s.len();
    read(r);
}
