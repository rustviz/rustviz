pub fn switched<'a>(mut v: &'a mut Vec<String>, w: &'a mut Vec<String>) {
        let r = &mut v[0];
        v = w;
        r.push('x');
        v.push(String::new());
    }
