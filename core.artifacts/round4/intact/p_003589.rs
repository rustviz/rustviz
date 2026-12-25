struct DropHold<'a> { slot: &'a mut String }
impl Drop for DropHold<'_> { fn drop(&mut self) {} }
fn sink(_s: String) {}
pub fn run(mut s: String, flag: bool) {
    let t = vec![2, 5];
    let p = (String::from("go"), String::from("b"));
    let mut u: Option<String> = if flag { Some(String::from("rs")) } else { None };
    let m1 = &mut s;
    m1.push('!');
    let mut cl2 = || {
        sink(p.0);
        let _ = p.1.len();
        let Some(le2) = u else {
            if flag {
                let _ = s.len();
                u = if flag { Some(String::from("rs")) } else { None };
            }
            return;
        };
    };
    cl2();
    let dh3 = DropHold { slot: &mut s };
    let _ = dh3.slot.len();
}
