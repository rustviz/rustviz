pub fn adjusted(a: [[String; 2]; 2], i: usize, mut j: usize) -> usize {
            j = 1;
            a[i].len() + a[j].len()
        }
