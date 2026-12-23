pub fn alternate(a: [String; 2], i: usize, b: [String; 2]) -> usize {
            let left = a[i].len();
            left + b.len()
        }
