pub fn changing(v: &Vec<String>, mut i: usize, pick: fn() -> usize) {
            let a = &v[i];
            i = 1;
            let b = &v[i];
            let c = &v[pick()];
            std::hint::black_box((a, b, c));
        }
