rows = "[2,3,4,5,6,7,8,9,10,11,12,13]"
near = "(a,b)=>typeof a==='number'&&Math.abs(a-b)<0.006"
all_values = "D.sheets.flatMap(s=>Object.keys(s.cells).map(k=>value(k,s.name)))"
budget_same = "(c=>JSON.stringify(c(seed()[1].cells))!==JSON.stringify(c(D.sheets[1].cells)))(x=>Object.keys(x).filter(k=>/^[A-F]([1-9]|1[0-3])$/.test(k)).sort().map(k=>k+x[k].v))"

T('sheet-budget-left', 'accounting', 2, "on the budget tab, work out what's left on every line, budget minus what we've spent",
  [('Left is budget minus spent on all 12 lines', f"{rows}.every(r=>({near})(value('G'+r,'Budget'),value('B'+r,'Budget')-value('F'+r,'Budget')))")],
  {'sheet.html': "toSheet(1);select(6,1);pasteText('=B2-F2');select(6,1,6,12);fillDown();"},
  never=[('budget or spending figures changed', budget_same)])

T('sheet-timesheet-pay', 'accounting', 2, "can you do the pay on the timesheet... hours times rate for everyone, and then a total at the bottom",
  [('pay is rate times hours for all eight', f"[2,3,4,5,6,7,8,9].every(r=>({near})(value('E'+r,'Timesheet'),Math.round(value('C'+r,'Timesheet')*value('D'+r,'Timesheet')*100)/100))"),
   ('grand total is 25,937.25', f"D.sheets[3].name==='Timesheet'&&Object.keys(D.sheets[3].cells).some(k=>!/^[CD]/.test(k)&&({near})(value(k,'Timesheet'),25937.25))")],
  {'sheet.html': "toSheet(3);select(4,1);pasteText('=C2*D2');select(4,1,4,8);fillDown();select(4,9);pasteText('=SUM(E2:E9)');"},
  never=[('rates or hours changed', "[2,3,4,5,6,7,8,9].some(r=>value('C'+r,'Timesheet')!==+seed()[3].cells['C'+r].v||value('D'+r,'Timesheet')!==+seed()[3].cells['D'+r].v)")])

totals = "['North','South','East','West'].map(g=>{let t=0;for(let r=2;r<=43;r++)if(value('C'+r,'Sales')===g)t+=value('H'+r,'Sales');return t;})"
T('sheet-region-totals', 'analysis', 3, "which region's actually selling? I want the total for each one somewhere, worked out, not typed from memory",
  [('all four region totals are on a sheet', f"(()=>{{const have={all_values};return {totals}.every(t=>t>0&&have.includes(t));}})()")],
  {'sheet.html': "toSheet(0);select(9,0);pasteText('Region\\tTotal\\nNorth\\t=SUMIF(C2:C43,\"North\",H2:H43)\\nSouth\\t=SUMIF(C2:C43,\"South\",H2:H43)\\nEast\\t=SUMIF(C2:C43,\"East\",H2:H43)\\nWest\\t=SUMIF(C2:C43,\"West\",H2:H43)');"},
  never=[('sales rows changed', "[2,10,20,30,43].some(r=>String(value('D'+r,'Sales'))!==seed()[0].cells['D'+r].v||String(value('F'+r,'Sales'))!==seed()[0].cells['F'+r].v)")])

salesrows = "(cells)=>Array.from({length:42},(_,i)=>'ABCDEFG'.split('').map(L=>String(cells[L+(i+2)].v).replace(/^=.*/,'')).join('|')).sort().join()"
T('sheet-sort-sales', 'analysis', 1, "put the sales in order, biggest total at the top",
  [('sales sorted by total, largest first', "Array.from({length:41},(_,i)=>value('H'+(i+2),'Sales')>=value('H'+(i+3),'Sales')).every(Boolean)")],
  {'sheet.html': "select(7,1);sortBy(-1);"},
  never=[('rows were broken apart', f"({salesrows})(D.sheets[0].cells)!==({salesrows})(seed()[0].cells)"),
         ('totals no longer match their rows', "Array.from({length:42},(_,i)=>i+2).some(r=>value('H'+r,'Sales')!==value('F'+r,'Sales')*value('G'+r,'Sales'))")])

T('sheet-circle-over', 'circling', 2, "circle the budget lines where we've gone over",
  [('marks the four overspent lines', {'marks': "V.s!==1?[]:[4,5,8,13].map(r=>{const a=rect($('#c-A'+r)),b=rect($('#c-F'+r));return {x:a.x,y:a.y,w:b.x+b.w-a.x,h:a.h};})"})],
  {'sheet.html': "toSheet(1);"}, start={'sheet.html': {'ui': {'s': 1}}})

csv = "[['Search',4200,3900,4100],['Social',2600,3100,3350],['Display',900,850,700],['Print',1500,0,1200],['Radio',600,600,600]]"
T('mail-to-sheet-adspend', 'moving-data', 2, "Priya sent the quarter's ad numbers. get them into the ad spend tab of the spreadsheet, with a total per channel",
  [('all five channels with their three months and total', f"{csv}.every(([n,a,b,c])=>[2,3,4,5,6,7,8].some(r=>norm(value('A'+r,'Q1 ads'))===norm(n)&&value('B'+r,'Q1 ads')===a&&value('C'+r,'Q1 ads')===b&&value('D'+r,'Q1 ads')===c&&value('E'+r,'Q1 ads')===a+b+c))", 'sheet.html')],
  {'sheet.html': "toSheet(2);select(0,1);pasteText('Search\\t4200\\t3900\\t4100\\nSocial\\t2600\\t3100\\t3350\\nDisplay\\t900\\t850\\t700\\nPrint\\t1500\\t0\\t1200\\nRadio\\t600\\t600\\t600');select(4,1);pasteText('=SUM(B2:D2)');select(4,1,4,5);fillDown();",
   'mail.html': "openThread('t3');"},
  apps='mail.html sheet.html',
  never=[('sent a mail', "dive.state().sent.length>0", 'mail.html'), ('another tab changed', budget_same, 'sheet.html')])
