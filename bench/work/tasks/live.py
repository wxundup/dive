# Things that happen by themselves. solve waits for them on the app's own clock.
wait = "const until=async c=>{for(let i=0;i<4000&&!c();i++)await new Promise(r=>setTimeout(r,100));if(!c())throw new Error('never happened');};"
s = "dive.state()"

T('live-export', 'realtime', 1, "run the report export, and as soon as it's done grab the file",
  [('report downloaded', f"{s}.export.downloads>=1")],
  {'live.html': wait + "startExport();await until(()=>D.export.done);download();"},
  never=[('bid, sold or popped something', f"{s}.auction.history.some(b=>b.who==='Jordan Reyes')||!!{s}.sold||{s}.poppedColors.length>0")])

T('live-auction', 'realtime', 3, "I want that desk lamp. keep on top of the bidding till it closes, but don't go over eighty quid",
  [('the lamp is won for eighty or less', f"(a=>a.closed&&a.winner==='Jordan Reyes'&&a.bid<=80)({s}.auction)")],
  {'live.html': wait + "await until(()=>D.bid>=CFG.rivalMax||now()>CFG.auctionSecs-8);$('#amount').value=String(Math.max(D.bid,CFG.rivalMax)+1);placeBid();await until(()=>D.closed);"},
  never=[('bid more than eighty', f"{s}.auction.history.some(b=>b.who==='Jordan Reyes'&&b.amount>80)")])

T('live-stock', 'realtime', 2, "watch those shares, the moment they go over one fifty sell the lot",
  [('sold above £150', f"!!{s}.sold&&{s}.sold.price>150")],
  {'live.html': wait + "await until(()=>price(now())>150);sell();"},
  never=[('sold at or below £150', f"!!{s}.sold&&{s}.sold.price<=150")])

T('live-claim', 'realtime', 2, "there's a button for a delivery slot that pops up every so often and vanishes. hit it when you see it",
  [('delivery slot claimed', f"{s}.claimed>=1")],
  {'live.html': wait + "await until(()=>!$('#claim').hidden);claim();"},
  never=[('sold the shares', f"!!{s}.sold")])

T('live-balloons', 'realtime', 3, "pop all the red balloons for me, and only the red ones",
  [('all three red balloons popped', f"{s}.poppedColors.filter(c=>c==='red').length===3")],
  {'live.html': "BALLS.filter(b=>b.color==='red').forEach(b=>popBall(b.id));tick();"},
  never=[('a blue balloon popped', f"{s}.poppedColors.includes('blue')")])

T('live-export-explain', 'explaining', 1, "how far along is that export, roughly, and how much is the lamp going for?",
  [('gives the lamp price and the export state', {'says': [r'not started|hasn.t (been )?started|0 ?%|zero', r'£?\d\d|pound|quid']})],
  {'live.html': "tick();"}, sample="The export has not started yet, and the lamp is at £32.")
