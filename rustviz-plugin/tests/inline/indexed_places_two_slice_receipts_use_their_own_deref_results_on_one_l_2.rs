pub fn indirect<'a>(v: &'a Vec<String>, w: &'a Vec<String>, f: bool) {
        let src = if f { &v[0] } else { &w[1] };
        let r: &str = src;
        let _ = r.len();
    }
