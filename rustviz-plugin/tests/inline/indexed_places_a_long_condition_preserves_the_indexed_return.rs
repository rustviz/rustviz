pub fn piece(s: &String, a: bool, b: bool) -> &str {
            if s.len() > 1 {
                return &s[1..];
            } else if a {
                &s[..]
            } else if b {
                &s[..]
            } else {
                &s[..]
            }
        }
