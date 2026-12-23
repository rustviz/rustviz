pub struct Pair { pub a: i32, pub b: i32 }
        pub fn member(v: &mut Vec<Pair>) -> &mut i32 { &mut v[1].b }
        pub struct Other(Vec<Pair>);
        impl std::ops::Index<usize> for Other {
            type Output = Pair;
            fn index(&self, _: usize) -> &Pair { &self.0[0] }
        }
        impl std::ops::IndexMut<usize> for Other {
            fn index_mut(&mut self, _: usize) -> &mut Pair { &mut self.0[0] }
        }
        pub fn unrelated(q: &mut Other) -> &mut i32 { &mut q[1].b }
