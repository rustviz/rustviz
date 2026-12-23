pub struct Proxy([i32; 2]);
        impl std::ops::Index<usize> for Proxy {
            type Output = i32;
            fn index(&self, _: usize) -> &i32 { &self.0[0] }
        }
        impl std::ops::IndexMut<usize> for Proxy {
            fn index_mut(&mut self, _: usize) -> &mut i32 { &mut self.0[0] }
        }
        pub fn custom(v: &mut Vec<Proxy>) {
            v[0][1] = 5;
        }
