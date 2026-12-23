fn neighbors(v:&mut Vec<String>,s:String){v[0].clear(); v[1]=s; v[2].push('a');}
    fn field(mut v:Vec<(String,String)>,s:String){v[0].1=s;}
    fn array(v:&mut [i32;4]){v[1]=2;}
    fn explicit(v:&mut Vec<i32>){*std::ops::IndexMut::index_mut(v,0)=2;}
    struct Wrapper(String);
    impl std::ops::Index<usize> for Wrapper {
        type Output=String;
        fn index(&self,_:usize)->&String {&self.0}
    }
    impl std::ops::IndexMut<usize> for Wrapper {
        fn index_mut(&mut self,_:usize)->&mut String {&mut self.0}
    }
    fn custom(mut w:Wrapper,s:String){w[1]=s;}
