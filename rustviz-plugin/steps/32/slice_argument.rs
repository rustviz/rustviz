#![allow(unused)]

fn see(x: &str, u: ()) {}
fn id(x: &str) -> &str { x }

fn wait(mut s: String) {
    see(s.as_str(), {
        let before = 1;
    });
    let q = id(s.as_str());
    println!("{q}");
    s = String::from("later");
}
