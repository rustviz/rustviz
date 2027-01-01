#![allow(unused)]

fn always<'a: 'static>(x: &'a str) -> &'static str { x }
fn part<'a: 'b, 'b>(x: &'a str, y: &str) -> &'b str { x }
fn pair<'a: 'b, 'b: 'a>(x: &'a str, y: &'b str) -> &'a str { y }

fn relay<'a: 'b, 'b>(x: &'a str, y: &'b str) -> &'b str {
    let a = part(x, y);
    let b = pair(a, y);
    b
}

fn printed() {
    let p = always("one");
    let r = relay(p, "two");
    println!("{r}");
}
