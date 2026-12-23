pub fn changed(v: &mut Vec<i32>, mut index: usize) {
            let r = &mut v[index];
            index += 1;
            *r = 1;
        }
