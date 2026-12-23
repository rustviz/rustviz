pub fn repoint<'a>(mut v: &'a Vec<String>, other: &'a Vec<String>) -> &'a String {
            let r = &v[0];
            v = other;
            r
        }
