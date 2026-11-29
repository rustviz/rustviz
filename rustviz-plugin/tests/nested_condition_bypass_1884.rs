fn look(text: &String) -> bool {
    std::hint::black_box(text).is_empty()
}

fn via_match(run: bool, tag: u8) {
    let mut s = String::from("match");
    let r = &s;
    if run {
        match tag {
            0 => {
                if look(r) {
                    let value = String::from("taken");
                    drop(value);
                }
            }
            _ => {}
        }
    }
    s.clear();
}

fn via_loop(run: bool) {
    let mut s = String::from("loop");
    let r = &s;
    if run {
        loop {
            if look(r) {
                let value = String::from("taken");
                drop(value);
            }
            break;
        }
    }
    s.clear();
}
