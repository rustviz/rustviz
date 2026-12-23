pub struct Proxy(i32);
        impl std::ops::Index<usize> for Proxy {
            type Output = i32;
            fn index(&self, _: usize) -> &i32 { &self.0 }
        }
        pub fn nested(v: &Vec<Proxy>) -> &i32 {
            &v[1][0]
        }
