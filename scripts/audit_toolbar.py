#!/usr/bin/env python3
"""Measure the desktop toolbar from rendered pixels, not from the Rust constants.

The reference geometry was measured on a Russian Windows screenshot at 100%
using the content area delimited by the 190-pixel and 374-pixel side panels.
No reference images, third-party assets or desktop state are shipped.
"""
from pathlib import Path
import argparse,json
from PIL import Image

LEFT=[("Поиск",35),("Текст",104),("Тема",166),("Показ",289),
      ("Редактирование",370),("Разбивка",453),("Библия",515),("Дополнительно",595)]
RIGHT=[("Контент",678),("Мультимедиа",587),("Вид зала",499),("Трансляция",417),
       ("Зрительный зал",317),("Сцена",222),("Статус",28)]
LINES=[135,422,484,546]
def measure(image):
    im=Image.open(image).convert("RGB")
    w,h=im.size
    if w<1384 or h<650:
        raise ValueError("Measurement requires 100% scaling at 1384×650 or larger")
    out={"size":[w,h],"controls":[],"lines":[],"missing":[],"background":list(im.getpixel((w//2,63)))}
    def bounds(x1,x2,y1,y2,threshold):
        ink=[(x,y)for y in range(y1,y2) for x in range(max(0,x1),min(w,x2)) if max(im.getpixel((x,y)))>threshold]
        if not ink:return None
        xx,yy=zip(*ink)
        return [min(xx),min(yy),max(xx),max(yy)]
    for n,anchor in LEFT+[(n,w-d)for n,d in RIGHT]:
        b=bounds(anchor-16,anchor+16,31,64,130)
        title=bounds(anchor-13,anchor+14,65,85,112)
        if not b or not title:
            out["missing"].append(n);continue
        x,y=(b[0]+b[2])/2,(b[1]+b[3])/2
        out["controls"].append({"title":n,"target":[anchor,48],"center":[x,y],
            "delta":[round(x-anchor,1),round(y-48,1)],"glyph":[b[2]-b[0]+1,b[3]-b[1]+1],
            "caption_ink_y":title[1::2]})
    for x in LINES+[w-374]:
        scores=[sum(min(im.getpixel((i,j)))>69 for j in range(34,59)) for i in range(x-2,x+3)]
        out["lines"].append({"x":x,"hits":max(scores)})
    out["bar_height"]=next((y for y in range(80,97)if max(im.getpixel((w//2,y)))<59 or max(im.getpixel((w//2,y)))>83),None)
    out["max_center_offset"]=max([abs(v) for entry in out["controls"]for v in entry["delta"]],default=999)
    out["passed"]=not out["missing"] and out["max_center_offset"]<=2 and out["background"]==[66]*3 and out["bar_height"]==88 and min(e["hits"] for e in out["lines"])>=21
    return out
if __name__=="__main__":
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("image",type=Path)
    parser.add_argument("--output",type=Path,required=True)
    args=parser.parse_args()
    result=measure(args.image)
    args.output.write_text(json.dumps(result,indent=2,ensure_ascii=False)+"\n")
    print(result["passed"],len(result["controls"]),result["bar_height"],result["max_center_offset"],result["missing"],result["lines"])
    if not result["passed"]:raise SystemExit(1)
