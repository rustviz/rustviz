pub struct Pair { pub a: i32, pub b: i32 }
        pub fn member(v: &mut Vec<Pair>) -> &mut i32 {
            &mut v[1].b
        }
