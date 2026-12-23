#!/usr/bin/env python3
"""Writes out/tyronne-os.img to ONE named USB stick through the desktop disk service, then reads it back.
Refuses anything but the exact stick whose serial number is given. usage: write-stick.py SERIAL"""
import sys,os,hashlib,subprocess,mmap,gi
from gi.repository import Gio,GLib
os.chdir(os.path.dirname(os.path.abspath(__file__))); serial=sys.argv[1]
def lb(col,dev): return subprocess.run(['lsblk','-dnbo',col,dev],capture_output=True,text=True,check=True).stdout.strip()
def target():
    m=[d for d in os.listdir('/sys/block') if d.startswith('sd') and lb('SERIAL','/dev/'+d)==serial]
    assert len(m)==1,f'expected one stick, found {m}'
    d='/dev/'+m[0]; assert lb('TRAN',d)=='usb' and lb('RM',d)=='1' and 8e9<int(lb('SIZE',d))<20e9,'not the expected stick'
    return d
img=os.environ.get('IMG','out/tyronne-os.img'); want=open(img+'.sha256').read().split()[0]
assert hashlib.file_digest(open(img,'rb'),'sha256').hexdigest()==want,'image is damaged'
dev=target(); print('stick',dev,serial,flush=True)
for p in subprocess.run(['lsblk','-nro','PATH,MOUNTPOINT',dev],capture_output=True,text=True).stdout.splitlines():
    if ' /' in p: subprocess.run(['udisksctl','unmount','-b',p.split()[0]],check=True)
bus=Gio.bus_get_sync(Gio.BusType.SYSTEM)
def opendev(mode,flags):
    r,fds=bus.call_with_unix_fd_list_sync('org.freedesktop.UDisks2','/org/freedesktop/UDisks2/block_devices/'+dev[5:],'org.freedesktop.UDisks2.Block','OpenDevice',GLib.Variant('(sa{sv})',(mode,{'flags':GLib.Variant('i',flags)})),GLib.VariantType('(h)'),Gio.DBusCallFlags.ALLOW_INTERACTIVE_AUTHORIZATION,600000,None,None)
    return fds.get(r.unpack()[0])
print('asking for permission',flush=True)
fd=opendev('rw',os.O_EXCL|os.O_CLOEXEC)
assert target()==dev; size=os.path.getsize(img); end=int(lb('SIZE',dev))
print('writing',flush=True)
def put(b):
    v=memoryview(b)
    while v: v=v[os.write(fd,v):]
with open(img,'rb') as f:
    while b:=f.read(4<<20): put(b)
os.lseek(fd,end-(1<<20),0); put(bytes(1<<20))   # clear the old backup partition table at the very end
os.fsync(fd); print('written, reading back',flush=True)
rd=opendev('r',os.O_DIRECT|os.O_CLOEXEC); buf=mmap.mmap(-1,4<<20); h=hashlib.sha256(); left=size
while left:
    n=os.readv(rd,[buf]); assert n>0; k=min(n,left); h.update(buf[:k]); left-=k
print('MATCH' if h.hexdigest()==want else 'DOES NOT MATCH',h.hexdigest(),flush=True); os.close(rd); os.close(fd)
sys.exit(h.hexdigest()!=want)
