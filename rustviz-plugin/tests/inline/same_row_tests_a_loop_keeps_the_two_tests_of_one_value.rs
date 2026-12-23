pub fn check(y:Option<u32>, flags:&[bool]) {
    for c in flags {
        if let Some(n) = y && let Some(r) = &y {
            if *c { break; }
            println!("{n} {r}");
        }
    }
}
