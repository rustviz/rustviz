pub fn changed_each_time() {
        let mut v = String::from("abc");
        for _ in 0..3 {
            let a = &v[..];
            let _ = a.len();
            v = String::from("def");
        }
    }
