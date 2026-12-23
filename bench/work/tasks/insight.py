piv = "dive.state().pivot"
one = lambda a, b: f"(p=>p.values.length===1&&p.values[0]==='revenue'&&((p.rows.join()==='{a}'&&p.columns.join()==='{b}')||(p.rows.join()==='{b}'&&p.columns.join()==='{a}')))({piv})"

T('insight-region-channel', 'analysis', 2, "break the revenue down by region against channel for me",
  [('pivot of revenue by region and channel', one('region', 'channel'))],
  {'insight.html': "tab('pivot');place('region','rows');place('channel','columns');place('revenue','values');"})

T('insight-north-export', 'analysis', 2, "I need just the north's online orders from the third quarter, as a spreadsheet file",
  [('one export of exactly those orders', "(l=>l.length===1&&['CSV','XLSX'].includes(l[0].format)&&l[0].what==='orders'&&l[0].filters.region==='North'&&l[0].filters.channel==='Online'&&l[0].filters.from==='2025-07-01'&&l[0].filters.to==='2025-09-30'&&!l[0].filters.product)(dive.state().exports)")],
  {'insight.html': "set('from','2025-07-01');set('to','2025-09-30');set('f-region','North');set('f-channel','Online');exportDlg();dlgOk();"},
  never=[('exported something else', "dive.state().exports.length>1")])

T('insight-circle-refunds', 'circling', 1, "circle the month where refunds went through the roof",
  [('marks the August refunds bar', {'marks': "[bar('ref','Aug')].filter(Boolean)"})],
  {'insight.html': "tab('dash');"})

T('insight-circle-top', 'circling', 2, "which two products make us the most? circle them on the chart",
  [('marks the two biggest product bars', {'marks': "byKey('product','revenue').slice(0,2).map(d=>bar('prod',d.label)).filter(Boolean)"})],
  {'insight.html': "tab('dash');"})

T('insight-refunds-explain', 'explaining', 3, "what was our worst month for refunds, and was it a particular channel?",
  [('names August, the amount and the channel', {'says': [r'aug', r'online', r'16,?9\d\d|17,?000|seventeen|17k']})],
  {'insight.html': "tab('dash');"}, sample="August was by far the worst at about 16,955 pounds, and Online was most of it.")
