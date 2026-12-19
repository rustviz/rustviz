from pathlib import Path
import json,sys,zlib,os,xml.etree.ElementTree as ET,collections,html
def get(f):return json.loads(zlib.decompress(f.read_bytes()))
def files(mode):
 return sorted((Path(os.environ['RUNDIR'])/'big'/mode).glob('**/*.rs.z'))
if __name__=='__main__':
 for f in files(sys.argv[1]):
    if not any(p in f.name for p in sys.argv[2:]):continue
    d=get(f)
    if 'audit' not in d:print(f.name,str(d.get('stderr','missing'))[-350:]);continue
    a=d['audit']
    print(f.name,len(a['records']),len(a['gaps']),a['errors'])
    for n in ET.fromstring(d['timeline_panel']).iter():
        t=n.get('data-tooltip-text')
        if t:print(n.get('data-rv-id'),html.unescape(t))
