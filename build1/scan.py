import sys,os
f=os.open(sys.argv[1],os.O_RDONLY); end=os.fstat(f).st_size; p=0; n=0; tot=0; tail=b''
while p<end:
    try: d=os.lseek(f,p,os.SEEK_DATA)
    except OSError: break
    h=os.lseek(f,d,os.SEEK_HOLE); p=d
    while p<h:
        b=os.pread(f,min(8<<20,h-p),p); n+=b.count(b'WINDOWS-PRIVATE-FILE')+b.count(b'NTFS    '); tot+=len(b); p+=len(b)
print(f'read {tot>>20} MB of real data, Windows traces found: {n}')
