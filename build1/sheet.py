import sys
from PIL import Image
d='/tmp/claude-1000/s/382835222960/scratchpad/vm/'; n=sys.argv[1:]; a=[Image.open(d+f+'.png').convert('RGB').crop((0,0,1000,520) if Image.open(d+f+'.png').size[0]>=1000 else None) for f in n]
c=min(2,len(a)); w,h=1000,520; o=Image.new('RGB',(w*c,h*((len(a)+c-1)//c))); [o.paste(x,(w*(i%c),h*(i//c))) for i,x in enumerate(a)]; o.save(d+'all.png')
