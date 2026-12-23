# marks.py DIR KIND [SUBSTR]: marks of a page with their events and texts
import sys,json,re,html
d=json.load(open(sys.argv[1]+'/page.json')); kind=sys.argv[2]; sub=sys.argv[3] if len(sys.argv)>3 else ''
s=d['timeline_panel']
for m in re.finditer(r'<[^>]*data-rv-id="([^"]*)"[^>]*>',s):
    t=m[0]; i=html.unescape(m[1])
    if kind not in i or sub not in i: continue
    tx=re.search(r'data-tooltip-text="([^"]*)"',t); ev=re.search(r'data-rv-event[s]?="([^"]*)"',t)
    print(i,'|',ev and ev[1],'|',re.sub('<[^>]*>','',html.unescape(html.unescape(tx[1]))) if tx else None)
