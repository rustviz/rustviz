// fx5: a `?` in the head of an if, match or while is qualified only in that head (and the bindings it feeds), never in the body's statements (D28).
fn f(v: &Vec<i32>, w: &Vec<i32>) -> Option<i32> {
    let t = String::from("hi");
    if let Some(m) = Some(v.first()?) {
        println!("{}", m);
        let a = w.first()?;
        println!("{} {}", a, t);
    }
    match v.last()? {
        n => println!("{} {}", n, t),
    }
    let r = v.first()?;
    println!("{} {}", r, t);
    while *v.first()? > 3 {
        let b = w.first();
        println!("{:?} {}", b, t);
    }
    Some(*r)
}
fn main() { f(&vec![1], &vec![2]); }
