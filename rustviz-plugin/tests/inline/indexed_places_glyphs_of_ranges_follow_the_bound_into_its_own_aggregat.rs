fn cuts<'a>(s: &'a String, t: &'a String, n: usize, m: usize) -> (&'a str, &'a str) {
         (&s[..n], &t[m..])
    }
