fn main() {
    let mut s = String::from("hi");
    let r = &mut s;
    let f = || -> () { panic!(); };
    // probe
    f();
    let _ = r.len();
}
