fn f(pair: &[String], mut i: usize, k: usize) -> usize {
            let a = pair[i].len();
            i = k;
            a + pair[i].len() + pair[2].len()
        }
