pub fn both(v: &mut Vec<String>, i: usize) {
            let a = &v[i];
            let b = &v[1];
            std::hint::black_box((a, b));
            let x = &mut v[0];
            x.clear();
        }
