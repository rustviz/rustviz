struct Door {
    code: String,
    tries: u32,
}

fn open(door: &mut Door, typed: &str) -> bool {
    let code = &door.code;
    match typed.len() {
        0 => return false,
        4 => println!("checking {typed}"),
        _ => println!("odd length"),
    }
    let same = code == typed;
    door.tries += 1;
    same
}
