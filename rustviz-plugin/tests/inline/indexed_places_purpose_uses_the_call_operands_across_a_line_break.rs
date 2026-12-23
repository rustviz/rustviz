pub fn explicit(v: &Vec<String>) {
            let chosen = std::ops::Index::index(v, 0);
            std::hint::black_box(chosen);
        }
