struct Guard<'a>(&'a mut String);

impl Drop for Guard<'_> {
    fn drop(&mut self) {
        self.0.push('b');
    }
}

fn owner_after_break_cleanup(flag: bool) -> String {
    let mut text = String::new();
    loop {
        if flag {
            text.push('a');
            break;
        } else {
            let _guard = Guard(&mut text);
            break;
        }
    }
    text.push('c');
    text
}

fn owner_moved_before_break_join(flag: bool) {
    let text = String::new();
    loop {
        if flag {
            drop(text);
            break;
        } else {
            let _ = text.len();
            break;
        }
    }
}

fn owner_at_two_break_targets(flag: bool) -> String {
    let mut text = String::new();
    'outer: loop {
        loop {
            if flag {
                text.push('o');
                break 'outer;
            } else {
                text.push('i');
                break;
            }
        }
        text.push('a');
        break;
    }
    text
}
