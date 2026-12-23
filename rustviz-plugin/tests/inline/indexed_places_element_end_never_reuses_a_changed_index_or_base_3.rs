pub fn changed_base<'a>(mut v: &'a mut Vec<i32>, w: &'a mut Vec<i32>) {
            let r = &mut v[0];
            v = w;
            *r = 0;
        }
