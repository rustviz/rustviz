struct Hold<'a> { r: &'a String }
fn may_fail(ok: bool) -> Result<String, i32> { if ok { Ok(String::from("ok")) } else { Err(1) } }
pub fn run(mut s: String, flag: bool) -> Result<String, i32> {
    let mut p = String::from("rs");
    let mut q2 = may_fail(flag)?;
    let mut cl3 = || {
        let mut bv3 = {
            if flag {
                q2 = String::from("ow");
                p = p + &q2;
            }
        };
        let mut mr4 = match flag {
            true => {
                let dm4 = &mut p;
                String::from("t")
            }
            false => {
                let hd4 = Hold { r: &q2 };
                let hr5 = &hd4;
                String::from("f")
            }
        };
    };
    Ok(s)
}
fn main() {}
