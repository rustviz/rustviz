enum Msg { Text(String), Pair(String, i32), Opt(Option<String>), Empty }
fn may_fail(ok: bool) -> Result<String, i32> { if ok { Ok(String::from("ok")) } else { Err(1) } }
pub fn run(mut s: String, flag: bool) -> Result<String, i32> {
    let mut t = if flag { Msg::Text(String::from("hi")) } else { Msg::Pair(String::from("b"), 2) };
    let u = String::from("go");
    let mut q1 = may_fail(flag)?;
    match t {
        Msg::Text(x) | Msg::Pair(x, 1 | 2) if x.len() > 0 => {
        }
        _ => {}
    }
    let mut bv1 = {
        let mut q1 = may_fail(flag)?;
        String::from("blk")
    };
    Ok(bv1)
}
fn main() {}

// These question marks share one cleanup tail after a guard.
// On the first early exit t still owns its Msg. On the second,
// "If it still has its value, that is dropped here." No second t.
