// shape: closures: a ? inside a closure that takes an owned String parameter.
// Found by crtri (probes/src/p17_try_closure.rs); class NC2.
fn main() {
    let parse = |s: String| -> Result<i32, std::num::ParseIntError> {
        let n: i32 = s.trim().parse()?;
        Ok(n + 1)
    };
    let r = parse(String::from("4"));
    println!("{:?}", r);
}
