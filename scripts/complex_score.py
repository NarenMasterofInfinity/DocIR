"""Compare reviewed table memberships with a saved manual docIR reference."""
import json, sqlite3, sys
from collections import Counter
from pathlib import Path

root = Path(sys.argv[1])
ref = sqlite3.connect(f'file:{sys.argv[2]}?mode=ro',uri=True)
def read(db):
    return json.loads(db.execute('select data from manifest').fetchone()[0])

cells=[list(ref.execute('select r,c from cells where s=?',[s])) for s in range(12)]
def extract(m):
    tables=[]
    for t in m['review']['regions']:
        if t['kind']!='table': continue
        s=t['sheet']
        group={(r,c) for r,c in cells[s] if any(y<=r<=b and x<=c<=d for y,x,b,d in t['boxes'])}
        tables.append((s,group,t['title'],t['ranges']))
    return tables

reference=extract(read(ref))
for model,rate,cache in [('gpt-6-luna',.1,.01),('gpt-6.1-terra',1,.05),('gpt-6.3-astra',8,.4)]:
    d=root/model
    uses=[json.loads(f.read_text())['usage'] for f in d.glob('*.json') if f.stem[0].isdigit()]
    cost=0
    for u in uses:
        info=u['input_tokens_details']
        cached=info.get('cached_tokens',0)
        cost+=rate*(u['input_tokens']-cached+.25*info.get('cache_write_tokens',0)+5*u['output_tokens'])+cache*cached
    print(model,len(uses),sum(u['input_tokens'] for u in uses),sum(u['output_tokens'] for u in uses),round(cost/1e6,5))
    if not (d/'timing.txt').exists():continue
    print((d/'timing.txt').read_text().strip())
    if not (d/'result.docir').exists():continue
    db=sqlite3.connect(f'file:{d}/result.docir?mode=ro',uri=True)
    assert db.execute('select bytes from source').fetchone()==ref.execute('select bytes from source').fetchone()
    m=read(db)
    assert m['review']['model']==model
    tables=extract(m)
    headings=set()
    for t in m['review']['regions']:
        if t['kind']=='heading':
            for r,c in cells[t['sheet']]:
                if any(y<=r<=b and x<=c<=d for y,x,b,d in t['boxes']):
                    headings.add((t['sheet'],r,c))
    caption_only=0
    hits=[]
    for s,a,title,box in reference:
        score,j=max([(len(a&b)/len(a|b),j) for j,(k,b,_,_) in enumerate(tables) if s==k]+[(0,-1)])
        hits.append(score)
        if 0<score<1 and all((s,r,c) in headings for r,c in a^tables[j][1]):
            caption_only+=1
        if score<1:print('diff',s+1,box,round(score,3),tables[j][3] if score else '-')
    print('tables',len(tables),'exact',hits.count(1),'caption_only',caption_only,'95%',sum(x>=.95 for x in hits),'sheets',sorted(Counter(s+1 for s,*_ in tables).items()))
