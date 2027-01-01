#![allow(unused)]

fn inside(mut s: String) {
    {
        let local = String::from("more");
        s.push_str(&local.clone())
        ;
    }
    let after = s;
}
