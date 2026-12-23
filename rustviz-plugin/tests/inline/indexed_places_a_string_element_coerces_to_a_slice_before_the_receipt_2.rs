pub struct Other(pub String);
        impl std::ops::Deref for Other {
            type Target = str;
            fn deref(&self) -> &str { "a static str unrelated to the indexed contents" }
        }
        pub fn alternative(v: &Vec<Other>) {
            let r: &str = &v[0];
            let _ = r.len();
        }
