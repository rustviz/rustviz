"""Display an occurrence from the independent ledger without resolving any IDs by hand."""
import gzip
import sys
import json


def show(doc,owner,index):
    assert doc["schema"]==2
    e, = (t for t in doc["events"] if (t["body"],t["index"])==(owner,index))
    print(doc["program"], e)
    for key in e["links"]:
        rec = doc["claims"][key]
        assert rec["body"]==owner and index in rec["indices"]
        print(key,rec["reason"],rec["indices"],"via",rec["via"])
        for evidence in rec["cites"]:
            m = doc["targets"][str(evidence["target"])]
            print(m["id"], "row",m["at"], "hit",m["hit"], "on",evidence["bindings"],
                  evidence["connection"],evidence["position"])
            for k,style in enumerate(("explain","brief")):
                start,size = evidence[style]
                print("  ",style," ".join(m["sentences"][k][start:start+size]))


if __name__=="__main__":
    _,path,name,b,n=sys.argv
    with gzip.open(path) as f:
        for row in f:
            if name.encode() in row:
                doc=json.loads(row)
                if doc["program"]==name:
                    show(doc,int(b),int(n))
                    break
        else:
            raise KeyError(name)
