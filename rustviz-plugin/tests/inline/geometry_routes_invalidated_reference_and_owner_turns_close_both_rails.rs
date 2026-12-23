fn f(c: bool, k: u8, s: String) {
    let result = if c {
        match k {
            1 => return,
            2 => return,
            3 => s,
            _ => 'pick: {
                if s.is_empty() { break 'pick String::new(); }
                s.clone()
            },
        }
    } else {
        String::new()
    };
    drop(result);
}
