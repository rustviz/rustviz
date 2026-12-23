fn give(_:usize,_:usize) {}
        fn f(mut v:Vec<usize>,src:Vec<usize>){
            Vec::insert(&mut v, 0, src[2]);
            give(1,src[0]);
        }
