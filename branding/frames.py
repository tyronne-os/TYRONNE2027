#!/usr/bin/env python3
"""Turns logo.html into tylogo.bin for the start-up screen. Runs on the HP only.
Format: "TYLOGO1\\0", width, height, frames, first looping frame, frames per second (u32 each), then for each
frame its packed length and a zlib block of RGB bytes, each frame XORed with the one before."""
import subprocess,sys,os,struct,zlib,json,time,base64
from PIL import Image
import io
here=os.path.dirname(os.path.abspath(__file__)); out=sys.argv[1]; W,FPS=1200,15
def xor(a,b): return (int.from_bytes(a,'little')^int.from_bytes(b,'little')).to_bytes(len(a),'little')
def main():
    src=open(here+'/logo.html').read()
    # On the start screen it sits under the Dell logo, on black
    css='<style>html,body{background:#000!important} body{place-items:center} .tyos-logo{width:%dpx!important}</style></head>'%W
    page=out+'.html'; open(page,'w').write(src.replace('</head>',css))
    H=int(W*0.29)//2*2
    r1,w1=os.pipe(); r2,w2=os.pipe()
    def fds(): a,b=os.dup(r1),os.dup(w2); os.dup2(a,3); os.dup2(b,4)
    p=subprocess.Popen(['google-chrome','--headless=new','--disable-gpu','--no-first-run','--remote-debugging-pipe','--allow-file-access-from-files','--user-data-dir='+out+'.prof','--window-size=%d,%d'%(W,H+200),'--hide-scrollbars','about:blank'],stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL,preexec_fn=fds,close_fds=False)
    os.close(r1); os.close(w2); buf=[b'']; n=[0]; sid=[None]
    try:
        def call(m,**k):
            n[0]+=1; q={'id':n[0],'method':m,'params':k}
            if sid[0]: q['sessionId']=sid[0]
            os.write(w1,json.dumps(q).encode()+b'\0')
            while True:
                while b'\0' not in buf[0]:
                    d=os.read(r2,1<<20); assert d,'chrome closed'; buf[0]+=d
                x,buf[0]=buf[0].split(b'\0',1); r=json.loads(x)
                if r.get('id')==n[0]: assert 'result' in r,r; return r['result']
        t=[x for x in call('Target.getTargets')['targetInfos'] if x['type']=='page'][0]['targetId']
        sid[0]=call('Target.attachToTarget',targetId=t,flatten=True)['sessionId']
        call('Emulation.setDeviceMetricsOverride',width=W,height=H,deviceScaleFactor=1,mobile=False)
        call('Page.enable'); call('Page.navigate',url='file://'+page); time.sleep(1)
        js='document.getAnimations({subtree:true}).forEach(a=>{a.pause();a.currentTime=%f})'
        intro=int(1.4*FPS); total=8*FPS; prev=bytes(W*H*3); o=[]; first=None
        for i in range(intro+total):
            # after the opening, the loop runs from 8.0 s to 16.0 s so that it joins up without a jump
            ms=i*1000/FPS if i<intro else ((i-intro)/FPS+ (intro/FPS))*1000
            call('Runtime.evaluate',expression=js%ms)
            im=Image.open(io.BytesIO(base64.b64decode(call('Page.captureScreenshot',format='png')['data']))).convert('RGB')
            assert im.size==(W,H),im.size
            # 6 bits a colour is plenty on black and packs far better
            b=bytes(im.point(lambda v:(v>>2)*255//63).tobytes()); x=xor(b,prev) if i else b
            o.append(zlib.compress(x,9)); prev=b
            if i in (4,10,16,19,25,31,40,55): im.save(out+f'.{i}.png')
            if i==intro: first=b
        last=xor(first,prev); o.append(zlib.compress(last,9))   # closes the loop
        with open(out,'wb') as f:
            f.write(b'TYLOGO1\0'+struct.pack('<5I',W,H,len(o),intro,FPS)); [f.write(struct.pack('<I',len(z))+z) for z in o]
        print(W,H,'frames',len(o),'bytes',os.path.getsize(out))
    finally: p.terminate(); p.wait()
main()
