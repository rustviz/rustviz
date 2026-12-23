pub fn slices(v: &mut Vec<String>, i: usize, mut j: usize) {
            let head = &v[..i];
            let tail = &v[i..];
            let whole = &v[..];
            j += 1;
            let variable = &v[1..j];
            std::hint::black_box((head, tail, whole, variable));
        }
