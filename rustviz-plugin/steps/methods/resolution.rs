fn erase(mut s: String) {
    s.clear();
}

mod measuring {
    trait Ruler {
        fn clear(&self) -> usize;
    }

    impl Ruler for String {
        fn clear(&self) -> usize {
            self.len()
        }
    }

    fn measure(s: String) -> usize {
        let old = &s;
        let n = s.clear();
        n + old.len()
    }
}

trait Count {
    fn increase(&mut self, by: i32) -> i32;
}

impl Count for i32 {
    fn increase(&mut self, by: i32) -> i32 {
        *self += by;
        *self
    }
}

fn current(mut x: i32) -> i32 {
    x.increase(1) + x
}

fn previous(mut x: i32) -> i32 {
    x + x.increase(1)
}

fn argument(mut x: i32) -> i32 {
    let old = &x;
    x.increase(*old)
}
