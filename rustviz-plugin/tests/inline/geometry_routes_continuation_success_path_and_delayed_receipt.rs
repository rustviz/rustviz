fn f(c: bool, k: u8, s: String) {
    let result = if c {
        match k {
            0 => 'pick: {
                if s.is_empty() { break 'pick s; }
                s.clone()
            },
            1 => return,
            2 => return,
            _ => s,
        }
    } else {
        String::new()
    };
    drop(result);
}
