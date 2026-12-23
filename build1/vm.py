#!/usr/bin/env python3
"""Boots out/tyronne-os.img in a throwaway virtual machine. Test tool, HP only.
usage: vm.py start [extra-kernel-words] | shot NAME | type TEXT | key NAME | stop | log"""
import socket,subprocess,sys,os,time,shutil
os.chdir(os.path.dirname(os.path.abspath(__file__))); R='/tmp/claude-1000/s/382835222960/scratchpad/vm'; os.makedirs(R,exist_ok=True); S=R+'/mon'
def mon(*cmds):
    s=socket.socket(socket.AF_UNIX); s.connect(S); s.settimeout(3); out=b''
    def rd():
        b=b''
        while not b.endswith(b'(qemu) '):
            x=s.recv(65536)
            if not x: break
            b+=x
        return b
    rd()
    for c in cmds: s.sendall(c.encode()+b'\n'); out+=rd(); time.sleep(0.04)
    s.close(); return out.decode(errors='replace')
K={' ':'spc','\n':'ret','-':'minus','.':'dot','/':'slash','|':'shift-backslash','>':'shift-dot','_':'shift-minus','&':'shift-7','=':'equal','"':'shift-apostrophe',"'":'apostrophe','~':'shift-grave_accent',':':'shift-semicolon','!':'shift-1','#':'shift-3','$':'shift-4','(':'shift-9',')':'shift-0','*':'shift-8',',':'comma'}
c=sys.argv[1]
if c=='start':
    # The HP has 7 GB: a VM and packing together once used it all up and closed the desktop app
    if subprocess.run(['pgrep','-x','mksquashfs'],stdout=subprocess.DEVNULL).returncode==0: sys.exit('packing is running, wait for it')
    free=int(next(l.split()[1] for l in open('/proc/meminfo') if l.startswith('MemAvailable')))//1024
    if free<int(os.environ.get('MEM','2560'))+340: sys.exit(f'only {free} MB free, not starting')
    E=os.environ.get
    if not E('KEEP'): shutil.copy('/usr/share/OVMF/OVMF_VARS_4M.fd',R+'/vars.fd')
    for f in ('mon','serial.log'):
        if os.path.exists(f'{R}/{f}'): os.unlink(f'{R}/{f}')
    img=sys.argv[2] if len(sys.argv)>2 else 'out/tyronne-os.img'
    a=['qemu-system-x86_64','-name','tyronne-test','-machine','q35,accel=kvm','-cpu','host','-smp','4','-m',E('MEM','2560'),
       '-drive','if=pflash,format=raw,readonly=on,file=/usr/share/OVMF/OVMF_CODE_4M.fd','-drive',f'if=pflash,format=raw,file={R}/vars.fd',
       '-drive',f'if=none,id=stick,format=raw,snapshot=on,file={img}','-device','qemu-xhci','-device','usb-storage,drive=stick,removable=on'+(',bootindex=0' if os.environ.get('F12') else ''),
       '-device','usb-kbd','-device','usb-tablet','-vga','std','-device','e1000e,netdev=n0','-netdev','user,id=n0,restrict=on','-device','usb-net,netdev=n1','-netdev','user,id=n1,restrict=on',
       '-serial',f'file:{R}/serial.log','-monitor',f'unix:{S},server,nowait','-qmp',f'unix:{R}/qmp,server,nowait','-display','none','-daemonize','-pidfile',R+'/pid']
    a+=['-smbios',f"type=0,vendor=Dell Inc.,version={E('BIOS','1.23.0')},date=01/01/2024",'-smbios',f"type=1,manufacturer=Dell Inc.,product=Precision 5530,serial=TEST123,sku={E('SKU','087D')}"]
    if E('NOSTICK'): a=[x for i,x in enumerate(a) if not ('id=stick' in x or 'usb-storage' in x or (x in('-drive','-device') and i+1<len(a) and ('id=stick' in a[i+1] or 'usb-storage' in a[i+1])))]
    if E('RW'): a=[x.replace('snapshot=on,','') for x in a]
    for i,d in enumerate(filter(None,E('DISK','').split(','))): a+=['-drive',f'if=none,id=nv{i},format=raw,discard=unmap,detect-zeroes=unmap,file={d}','-device',f'nvme,drive=nv{i},serial=TESTDRIVE{i}']
    if E('WPBT'): a+=['-acpitable',f"sig=WPBT,data={E('WPBT')}"]
    if E('ONCE'): a+=['-no-reboot']
    subprocess.run(a,check=True); print('started')
elif c=='shot':
    mon(f'screendump {R}/s.ppm'); time.sleep(.5)
    from PIL import Image; Image.open(R+'/s.ppm').save(f'{R}/{sys.argv[2]}.png'); print(f'{R}/{sys.argv[2]}.png')
elif c=='type': mon(*[f'sendkey {K.get(x, "shift-"+x.lower() if x.isupper() else x)}' for x in sys.argv[2].replace('\\n','\n')])
elif c=='key': mon(f'sendkey {sys.argv[2]}')
elif c=='mon': print(mon(sys.argv[2]))
elif c=='stop': mon('quit') if os.path.exists(S) else None
elif c=='click':
    import json
    q=socket.socket(socket.AF_UNIX); q.connect(R+'/qmp'); f=q.makefile('rw'); f.readline()
    def do(d): f.write(json.dumps(d)+'\n'); f.flush(); return f.readline()
    do({'execute':'qmp_capabilities'}); x,y,w,h=map(int,sys.argv[2:6])
    ab=lambda v,m:int(v*32767/m)
    do({'execute':'input-send-event','arguments':{'events':[{'type':'abs','data':{'axis':'x','value':ab(x,w)}},{'type':'abs','data':{'axis':'y','value':ab(y,h)}}]}}); time.sleep(.3)
    for d in (True,False): do({'execute':'input-send-event','arguments':{'events':[{'type':'btn','data':{'down':d,'button':'left'}}]}}); time.sleep(.12)
elif c=='log': print(open(R+'/serial.log',errors='replace').read()[-6000:])
