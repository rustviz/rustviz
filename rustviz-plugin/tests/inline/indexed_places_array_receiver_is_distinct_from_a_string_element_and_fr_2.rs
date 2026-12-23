pub fn free(a: [String; 2]) -> usize {
            fn len(_: &[String]) -> usize { 0 }
            len(&a)
        }
        pub fn explicit(a: [String; 2]) -> usize { <[String]>::len(&a) }
        pub fn wrapped(a: [String; 2]) -> usize { (&a as &[String]).len() }
        pub fn not_slice(a: [String; 2]) -> usize {
            trait Local { fn len(&self) -> usize; }
            impl Local for [String; 2] { fn len(&self) -> usize { 2 } }
            a.len()
        }
