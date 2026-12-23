#!/usr/bin/env python3
"""MANDATORY before every USB build. Runs on the HP only, never on the Tyronne OS computer.
usage: check-updates.py CODE [CODE...]     CODE = Dell hardware code (Precision 5530 = 087D)
Reads Dell's official catalog and the Linux kernel list as plain data. Keeps BIOS and firmware only.
Never keeps Windows drivers, apps, or anything on the block list. Writes files/etc/tyronne/models/CODE.conf"""
import sys,os,re,json,time,hashlib,subprocess,datetime,xml.etree.ElementTree as E
B=os.path.dirname(os.path.abspath(__file__)); C=B+'/cache'; os.makedirs(C,exist_ok=True)
OUT=B+'/../files/etc/tyronne/models'; FW=B+'/../../dell-firmware'; os.makedirs(FW,exist_ok=True)
BLOCK=[l.strip().lower() for l in open(B+'/blocklist.txt') if l.strip() and not l.startswith('#')]
def get(url,to):
    subprocess.run(['curl','-sS','-f','--proto','=https','-m','300','-o',to+'.part',url],check=True); os.replace(to+'.part',to)
def key(v): return [int(x) for x in re.findall(r'\d+',v)]
kern=open(B+'/../../kernel/src/include/config/kernel.release').read().strip().split('-')[0]
get('https://www.kernel.org/releases.json',C+'/kernel.json')
line='.'.join(kern.split('.')[:2])+'.'; new=max([r['version'] for r in json.load(open(C+'/kernel.json'))['releases'] if r['version'].startswith(line)],key=key,default=None)
if not new: sys.exit(f'STOP: Linux {line}x is no longer supported, move to a newer line')
if key(new)>key(kern): sys.exit(f'STOP: Linux {new} is out and this build has {kern}. Rebuild the kernel first')
print(f'Linux {kern}: newest in its line')
get('https://downloads.dell.com/catalog/CatalogPC.cab',C+'/CatalogPC.cab')
subprocess.run(['7z','e','-y','-o'+C,C+'/CatalogPC.cab','CatalogPC.xml'],check=True,stdout=subprocess.DEVNULL)
root=E.parse(C+'/CatalogPC.xml').getroot(); base='https://'+root.get('baseLocation'); assert base=='https://downloads.dell.com',base
tag=lambda e:e.tag.split('}')[-1]
def disp(c,name):
    for q in c:
        if tag(q)==name: return next(((x.text or '').strip() for x in q if tag(x)=='Display'),'')
    return ''
pins=dict(l.split()[::-1] for l in open(B+'/pinned-sha256.txt') if l.strip() and not l.startswith('#'))
for code in [a.upper() for a in sys.argv[1:]]:
    name,bios,fw,drop=None,None,{},0
    for c in root:
        if tag(c)!='SoftwareComponent': continue
        hit=[(b,m) for s in c if tag(s)=='SupportedSystems' for b in s for m in b if tag(m)=='Model' and (m.get('systemID') or '').upper()==code]
        if not hit: continue
        brand,m=hit[0]; name=f"{next(x.text for x in brand if tag(x)=='Display')} {next(x.text for x in m if tag(x)=='Display')}"
        t=disp(c,'ComponentType'); n=disp(c,'Name').split(',')[0]
        if any(re.search(r'\b'+re.escape(w)+r'\b',n.lower()) for w in BLOCK): drop+=1; continue
        if t=='BIOS':
            if bios is None or key(c.get('dellVersion'))>key(bios.get('dellVersion')): bios=c
        elif t=='Firmware' and 'power management utility' not in n.lower(): fw[n]=c.get('vendorVersion')
        else: drop+=1
    if bios is None: sys.exit(f'STOP: Dell lists no BIOS for hardware code {code}, so this model is not checked')
    f=os.path.basename(bios.get('path')); assert re.fullmatch(r'[\w.-]+\.exe',f,re.I),f
    p=f'{FW}/{f}'
    if not os.path.exists(p): get(base+'/'+bios.get('path'),p)
    d=open(p,'rb').read(); sha=hashlib.sha256(d).hexdigest()
    assert len(d)==int(bios.get('size')) and hashlib.md5(d).hexdigest()==bios.get('hashMD5').lower(),'BIOS file does not match the Dell catalog'
    assert pins.get(f,sha)==sha,'BIOS file does not match the fingerprint on the Dell page'
    os.makedirs(OUT,exist_ok=True)
    with open(f'{OUT}/{code}.conf','w') as o:
        o.write(f"name={name}\ncode={code}\nchecked={datetime.date.today()}\ncatalog={root.get('dateTime')[:10]}\nbios={bios.get('dellVersion')}\nbios_file={f}\nbios_sha256={sha}\n")
        for n,v in sorted(fw.items()): o.write(f'firmware={n} | {v}\n')
    print(f"{name} ({code}): BIOS {bios.get('dellVersion')} verified{' against the Dell page too' if f in pins else ' (catalog fingerprint only)'}; {len(fw)} firmware notes kept; {drop} drivers and apps ignored")
