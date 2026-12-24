v = "dive.state().values"
def only(*ids):
    return f"Object.keys(DEFAULTS).some(k=>!{list(ids)}.includes(k)&&D.values[k]!==DEFAULTS[k])"
def chg(**kw):
    return ''.join(f"changeValue('{k}',{str(x).lower() if isinstance(x, bool) else repr(x)});" for k, x in kw.items())

T('slicer-petg', 'complex', 2, "set this up for PETG, nozzle at two forty, bed at eighty, and drop the fan to forty percent",
  [('PETG with those temperatures and fan', f"(x=>x.material==='PETG'&&x.nozzleTemp===240&&x.bedTemp===80&&x.fan===40)({v})")],
  {'slicer.html': chg(material='PETG', nozzleTemp=240, bedTemp=80, fan=40)},
  never=[('an unrelated setting changed', only('material', 'nozzleTemp', 'nozzleFirst', 'bedTemp', 'bedFirst', 'fan')), ('sliced', "dive.state().slices.length>0")])

T('slicer-supports-brim', 'complex', 2, "it's got a big overhang and it keeps coming off the bed. turn on tree supports, support from fifty degrees, and give it a six mil brim",
  [('tree supports at 50 degrees', f"(x=>x.supports&&x.supportType==='Tree'&&x.overhang===50)({v})"),
   ('6 mm brim', f"(x=>x.adhesion==='Brim'&&x.brimWidth===6)({v})")],
  {'slicer.html': chg(supports=True, supportType='Tree', overhang=50, adhesion='Brim', brimWidth=6)},
  never=[('an unrelated setting changed', only('supports', 'supportType', 'overhang', 'adhesion', 'brimWidth'))])

T('slicer-bracket-preset', 'complex', 3, "start from the fine preset, then make it forty percent gyroid with four walls, save that as a preset called bracket strong, and slice it",
  [('preset saved with those values', "(p=>!!p&&p[1].layerHeight===0.12&&p[1].infill===40&&p[1].pattern==='Gyroid'&&p[1].walls===4)(Object.entries(D.saved).find(([n])=>norm(n)==='bracketstrong'))"),
   ('sliced once with those values', "(l=>l.length===1&&l[0].values.layerHeight===0.12&&l[0].values.infill===40&&l[0].values.pattern==='Gyroid'&&l[0].values.walls===4)(dive.state().slices)")],
  {'slicer.html': "applyPreset('0.12 mm Fine');" + chg(infill=40, pattern='Gyroid', walls=4) + "savePreset();set('pn','Bracket strong');dlgOk();slice();dlgOk();"},
  never=[('saved more than one preset', "Object.keys(D.saved).length>1")])

T('slicer-explain-ironing', 'explaining', 1, "what's that ironing option actually do?",
  [('says it smooths the top surfaces with a second pass', {'says': [r'top', r'smooth|flat', r'nozzle|second pass|again|once more|(?:final|extra|another|low-flow) pass']})],
  {'slicer.html': "toTab('Print settings');showHelp('ironing');"}, never=[('changed a setting', only())],
  sample="Ironing runs the hot nozzle over the top surfaces a second time with very little plastic, so they come out smooth.")

T('slicer-z-hop', 'complex', 3, "there's little scars on the surface where the head travels over. turn z hop up to point six, and put the seam at the back while you're in there",
  [('Z hop 0.6 and seam at the rear', f"(x=>x.zhop===0.6&&x.seam==='Rear')({v})")],
  {'slicer.html': chg(zhop=0.6, seam='Rear')}, never=[('an unrelated setting changed', only('zhop', 'seam'))])
