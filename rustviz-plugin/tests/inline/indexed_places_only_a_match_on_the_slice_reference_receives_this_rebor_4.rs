pub struct Fake;
    impl std::ops::Index<std::ops::RangeFull> for Fake {
        type Output = [u8];
        fn index(&self, _: std::ops::RangeFull) -> &[u8] { &[0] }
    }
    pub fn distractor(v: Fake) -> bool {
        match &v[..] { [] => true, _ => false }
    }
