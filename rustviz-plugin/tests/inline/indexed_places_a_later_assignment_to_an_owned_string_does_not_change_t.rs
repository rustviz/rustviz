pub fn old_value() {
            let mut s = String::from("old");
            let view = &s[..];
            drop(s);
            s = String::from("new");
            drop(s);
        }
