struct Custom(Vec<String>);
        impl std::ops::Index<usize> for Custom {
            type Output=String;
            fn index(&self,_i:usize)->&String { &self.0[0] }
        }
        impl std::ops::IndexMut<usize> for Custom {
            fn index_mut(&mut self,_i:usize)->&mut String { &mut self.0[0] }
        }
        fn f(xs:&mut Custom, new:String) { xs[1] = new; }
