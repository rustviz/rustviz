"""Read the viewer again after editing an actual SVG outside the worktree."""
from question_cases import *
from links.svg_replays import words, structural
from read import get
from xml.sax.saxutils import escape
import html,json,re,shutil,subprocess,tempfile,zlib

viewer=Path("rustviz-lib/src/helpers.js")
work=[]


def changed(source,panel,kind,identity,style,svg,expected):
    name=source.relative_to(base).parts
    root=scratch/"in"/str(len(work))
    f=root.joinpath(*name[1:])
    f.parent.mkdir(parents=True)
    f.write_bytes(zlib.compress(json.dumps(dict(code_panel=panel,timeline_panel=svg)).encode()))
    shutil.copyfile(source.with_suffix(".rustc"),f.with_suffix(".rustc"))
    work.append((root,f,kind,identity,style,expected))


def total(d):
    return sum(v for k,v in d.stats.items() if k.startswith("question "))


def prepare(source,d,m,heading):
    raw=get(source)
    panel=raw["code_panel"]
    svg=raw["timeline_panel"]
    key="(?:"+"|".join(map(re.escape,{m.id,escape(m.id)}))+")"
    node=re.compile(r'<[^<>]*\bdata-rv-id="'+key+r'"[^<>]*>')
    part,=node.findall(svg)
    changed(source,panel,"control",m.id,None,svg,total(d))

    def edit(kind,change,style=None):
        damaged=change(part)
        assert damaged!=part,(m.id,kind,part[:120])
        altered=node.sub(lambda x:damaged,svg)
        changed(source,panel,kind,m.id,style,altered,total(d))
    encoded=escape(html.escape(heading))
    for i in (0,1):
        edit("words",words(i,encoded,"When other? succeeds, "),i)
    edit("both generic",lambda p:words(0,encoded,"On this path, ")(words(1,encoded,"On this path, ")(p)))
    wrong = ("After two ? operations succeed, " if heading.startswith("After three") else
             "When two ? operations succeed and the next fails, " if "three ?" in heading else
             "When other? fails, ")
    edit("both wrong",lambda p:words(0,encoded,wrong)(words(1,encoded,wrong)(p)))
    for kind in ("role","row","lane","source","hidden"):
        edit(kind,structural(kind))
    if m.role=="fn":
        edit("destination",structural("destination"))
    else:
        edit("column",structural("column"))
    if m.lane and m.id in d.tips:
        edit("no-lane",structural("no-lane"))


with tempfile.TemporaryDirectory(dir=base,prefix="question-svg-") as folder:
    scratch=Path(folder)
    for src,d,b,i,test,head in cases(sys.argv[1:]):
        prepare(src,d,d.marks[i],head)
    subprocess.run(["node","scripts/rv3_hovers.mjs",viewer,scratch/"in",scratch/"view"],check=True)
    rb.args.view=scratch/"view"
    for root in list(rb.args.view.iterdir()):
        root.rename(root.with_name("hit-"+root.name))
    failed=0
    for root,f,kind,key,style,count in work:
        d=rb.Drawing(root,f)
        inspect(d)
        if kind=="control":
            assert total(d)==count and count and not d.issues,(d.name,key,d.issues)
        elif kind=="hidden":
            assert not any(m.id==key and m.hit for m in d.marks) and total(d)<count,(d.name,key)
        else:
            caught={x["style"] for x in d.issues if x["reached"] and x["mark"]==key}
            if not (style in caught if style!=None else caught=={0,1}):
                print("FAILED",d.name,key,kind,style,caught,flush=True)
                failed+=1
                continue
        counts[kind,style]+=1
    print(len(work),failed,dict(counts))
    assert not failed
