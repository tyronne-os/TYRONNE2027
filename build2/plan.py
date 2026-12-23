import json,csv
rows=list(csv.DictReader(open('models.tsv'),delimiter='\t'))
out=[];seen=set();big=0
SMALL=('.json','.txt','.yaml','.yml','.model','.jinja','.tiktoken')
def add(folder,repo,e,rev):
    k=(folder,repo,e['path'])
    if k in seen: return
    seen.add(k); out.append((folder,repo,rev,e['path'],str(e['size']),(e.get('lfs') or {}).get('oid','-')))
trees={}
for r in rows:
    if r['sign_in']!='no': continue
    n=r['repo'].replace('/','__'); rev=open(f'meta/{n}.rev').read().strip()
    t=trees.setdefault(r['repo'],{e['path']:e for e in json.load(open(f'meta/{n}.tree.json')) if e['type']=='file'})
    e=t.get(r['file'])
    if not e: print('MISSING',r['repo'],r['file']); continue
    if e['size']!=int(r['bytes']): print('SIZE DIFFERS',r['file'],e['size'],r['bytes'])
    if '..' in e['path'] or e['path'].startswith('/'): raise SystemExit('bad path')
    add(r['folder'],r['repo'],e,rev); big+=1
for r in rows:
    if r['sign_in']!='no' or r['repo'].endswith('GGUF') or 'whisper.cpp' in r['repo'] or 'VoiceConversionWebUI' in r['repo']: continue
    rev=open('meta/'+r['repo'].replace('/','__')+'.rev').read().strip()
    for p,e in trees[r['repo']].items():
        voice='pocket-tts' in r['repo'] and p.endswith('.safetensors') and e['size']<30e6
        if '..' not in p and ((p.endswith(SMALL) and e['size']<30e6) or voice): add(r['folder'],r['repo'],e,rev)
open('download.tsv','w').write('\n'.join('\t'.join(x) for x in out)+'\n')
print('big',big,'small',len(out)-big,'total GB',round(sum(int(x[4]) for x in out)/1e9,2),'no sha',sum(x[5]=='-' for x in out[:big]))
print(*[f'{x[0]} {x[3]} {x[4]}' for x in out[big:]],sep='\n')
