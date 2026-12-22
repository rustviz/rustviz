fn main() {
    let mut v = vec![String::from("a")];
    let loud = v.len() == 1;
    let mut slot = None;
    if loud {
        slot = v.get_mut(0);
    }
    println!("ready");
    if let Some(s) = slot {
        s.push('!');
    }
    println!("{:?}", v);
}
