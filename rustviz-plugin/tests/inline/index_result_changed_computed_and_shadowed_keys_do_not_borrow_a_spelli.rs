fn f(mut v:Vec<usize>, mut j:usize, i:usize, next:fn()->usize) {
        v[j]=3; j+=1; v[j]=7;
        v[next()]=9;
        { let i=i+1; v.push(v[i]); }
        v.push(v[i]);
    }
