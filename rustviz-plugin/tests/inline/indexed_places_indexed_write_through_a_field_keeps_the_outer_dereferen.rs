pub struct Holder<'a> { r: &'a mut i32 }
        pub fn field(hs: &mut Vec<Holder<'_>>) {
            *hs[0].r += 1;
        }
