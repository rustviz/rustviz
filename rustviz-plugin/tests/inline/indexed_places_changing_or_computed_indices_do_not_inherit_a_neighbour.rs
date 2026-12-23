fn f(pair: &[String], pick: fn() -> usize) -> usize {
            pair[pick()].len() + pair[2].len()
        }
