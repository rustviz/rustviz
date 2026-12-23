fn f(mut v:Vec<usize>, b:bool) {
        fn read(_: &usize) {}
        let local=v[1];
        v.insert(0,local);
        v.push(v[0]+v[1]);
        read(&v[0]);
        v.push(if b {v[0]} else {v[1]});
        v.push(v[2]);
    }
    fn field(v:Vec<(usize,usize)>,mut w:Vec<usize>){w.push(v[0].0);}
