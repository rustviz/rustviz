pub struct Pair { pub a: i32, pub b: i32 }
        pub fn stable(v: &mut Vec<Pair>, i: usize) -> &mut i32 { &mut v[i].a }
        pub fn dynamic(v: &mut Vec<Pair>, mut i: usize) -> &mut i32 {
            i += 1;
            &mut v[i].a
        }
