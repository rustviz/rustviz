"""Reject missing, foreign or reordered success words inserted into a
launch/failure pair. Check the new admission rule beyond L118's tests.
"""
from observe_case import Trial,summary,replace,only
from rv3_link_question_moves import question_moves
from rv3_write_order import arguments,payloads

f="call_arg_before_try_1195"
for i,ids,consumer in [(4,[4,6,15],"take"),(36,[36,39,52],"put"),(69,[69,71,80],"eat")]:
    x=Trial(question_moves,f,10,i)
    b=x.b
    assert list(x.claim[0])==ids
    t,route,source,formal,outer=only(r for r in arguments(b,list(payloads(b)))if r[1][0]==i)
    assert (source,formal,outer)==('bar','_b',consumer)
    target=x.claim[1][0][0]
    assert x.claim[1]==[(target,[0,1],[0,1]),(target,[4,1],[5,1])]
    for s in (0,1):
        def corrupt(label,words):
            pair=list(t.m.words)
            pair[s]=" ".join(words)
            x.reject([(b.d.marks,target,replace(t.m,words=pair))],label+" "+str(s))
        strict=[a+v for a,v in t.words[s]]
        assert t.m.words[s]==' '.join(strict)
        for j in range(1,len(strict)-1):
            corrupt("lost clause",strict[:j]+strict[j+1:])
            corrupt("wrong clause",strict[:j]+["Other event."]+strict[j+1:])
            corrupt("extra clause",strict[:j]+["Other event."]+strict[j:])
            corrupt("repetition",strict[:j]+strict[j-1:])
        for j in range(1,len(strict)-2):
            corrupt("swap",strict[:j]+strict[j:j+2][::-1]+strict[j+2:])
        for word in ("_b",consumer):
            corrupt("recipient",[v.replace(word,"elsewhere")for v in strict])
        for heading in ("On this path, ","If the result is Err, ","When ? succeeds, "):
            if heading==t.words[s][1][0]:continue
            corrupt("wrong path",[w if j in (0,len(strict)-1)or not t.words[s][j][0]else heading+t.words[s][j][1]
                                  for j,w in enumerate(strict)])
    x.change(route[-1],"ordinal",0)
    x.change(route[-1],"move_out",[])
    x.change(route[4],"unsize_slice",True)
    x.change(route[3],"place",dict(local=0,projection=[]))
    x.change(route[2],"type","Other")
summary()
