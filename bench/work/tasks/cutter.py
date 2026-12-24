# Times are judged with 0.35 s of slack, what a drag or a razor click can hit.
iv = "dive.state().clips.filter(c=>c.name==='Interview_Lena.mp4').sort((a,b)=>a.start-b.start)"
# the kept parts of the interview, as merged source ranges
kept = f"({iv}.map(c=>[c.in,c.in+c.dur]).sort((a,b)=>a[0]-b[0]).reduce((m,r)=>{{const l=m.at(-1);if(l&&r[0]-l[1]<0.35)l[1]=Math.max(l[1],r[1]);else m.push([...r]);return m;}},[]))"
def ranges(*want):
    return f"(k=>k.length==={len(want)}&&" + '&&'.join(f"Math.abs(k[{i}][0]-{a})<=0.35&&Math.abs(k[{i}][1]-{b})<=0.35" for i, (a, b) in enumerate(want)) + f")({kept})"
tight = "(l=>l.every((c,i)=>!i||Math.abs(c.start-(l[i-1].start+l[i-1].dur))<0.15))(onTrack('V1'))"
others = lambda ids, f='': f"seed().some(o=>!{ids}.includes(o.id)&&(c=>!c||c.dur!==o.dur||c.in!==o.in||c.volume!==o.volume{f})(clip(o.id)))"

T('cutter-trim-start', 'video', 1, "lop the first four seconds off the interview, it's just Lena getting settled, and close up the hole",
  [('interview starts four seconds into the footage and the hole is closed', f"{ranges((4, 40))}&&{tight}")],
  {'cutter.html': "trim('v2','start',10);closeGaps();"},
  never=[('another clip was cut', others("['v2']")), ('the storefront shot moved', "clip('v1')?.start!==0")])

T('cutter-cough', 'video', 3, "there's a cough in the interview, from about twelve to fifteen seconds on the timeline. cut it out and pull everything up so there's no gap",
  [('only the cough is gone', ranges((0, 6), (9, 40))), ('video runs without a gap', f"{tight}&&Math.abs(clip('v5').start-57)<=0.4")],
  {'cutter.html': "split('v2',12);const b=V.sel[0];split(b,15);V.sel=[b];rippleDelete();"},
  never=[('another clip was cut', others("['v2']")), ('music or effects were cut', "clip('m1')?.dur!==64||clip('a1')?.start!==0.5")])

T('cutter-music-down', 'video', 1, "the music's way too loud over Lena talking, take it down to like twenty percent",
  [('music at 20%', "(l=>l.some(c=>c.volume===20)&&l.every(c=>c.volume===20||c.start+c.dur<=6.35||c.start>=45.65))(onTrack('A2'))")],
  {'cutter.html': "V.sel=['m1'];render();set('p-vol','20');"},
  never=[('something else changed volume', "D.clips.some(c=>c.track!=='A2'&&c.volume!==100)")])

cap = "D.clips.filter(c=>c.track==='T1'&&c.id!=='t1')"
T('cutter-caption', 'video', 2, "when the interview starts I want a name caption, Lena Vogt, owner, up for four seconds",
  [('one new caption at the interview start', f"(l=>l.length===1&&Math.abs(l[0].start-6)<=0.35&&Math.abs(l[0].dur-4)<=0.35&&norm(l[0].text)==='lenavogtowner')({cap})")],
  {'cutter.html': "setTime(6);captionDlg();set('cap-text','Lena Vogt, owner');set('cap-dur','4');dlgOk();"},
  never=[('the old caption changed', "(c=>!c||c.text!=='Bluefin Bakery, Ashford'||c.start!==1)(clip('t1'))"), ('a video clip changed', others("['t1']", "||c.start!==o.start"))])

T('cutter-swap-export', 'video', 3, "swap the two b-roll shots so the oven comes first, cross fade into it from the interview, then export the whole thing as bluefin final, ten eighty",
  [('oven shot now before the kneading, no gaps', f"clip('v4')&&clip('v3')&&Math.abs(clip('v4').start-46)<=0.35&&Math.abs(clip('v3').start-52)<=0.35&&{tight}"),
   ('cross fade into the oven shot', "clip('v4').transition?.type==='crossfade'"),
   ('exported once at 1080p with the right name', "(l=>l.length===1&&norm(l[0].name)==='bluefinfinal'&&l[0].resolution==='1080p')(dive.state().exports)")],
  {'cutter.html': "swap('v3','v4');V.sel=['v4'];addTransition();exportDlg();set('ex-name','bluefin-final');set('ex-res','1080p');dlgOk();"},
  never=[('a transition somewhere else', "D.clips.some(c=>c.id!=='v4'&&c.transition)"), ('a clip was trimmed', others("[]"))])
