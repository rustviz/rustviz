fn may_get(ok: bool) -> Option<String> { if ok { Some(String::from("ok")) } else { None } }
pub fn run(mut s: String, flag: bool) -> Option<String> {
    let mut p: Option<String> = if flag { Some(String::from("ok")) } else { None };
    let mut q1 = may_get(flag)?;
    let Some(le2) = p else {
        let dm3 = &mut s;
        return None;
    };
    Some(q1)
}
fn main() {}
