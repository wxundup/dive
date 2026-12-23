// Shared message engine of the three chat apps. Each app gives CHATS, MSGS and its own view.
const ME='Jordan Reyes';
const REACTS=['👍','❤️','🎉','👀','✅','😂'];
let seq=0;
const M=(chat,from,text,time,o={})=>({id:o.id||'x'+(++seq),chat,from,text,time,reactions:{},...o});
function filler(msgs,chat,who,lines,n,seed,day='Mon'){const r=rng(seed);for(let i=0;i<n;i++)msgs.push(M(chat,pick(r,who),lines[(i*7+seed)%lines.length],`${day} ${String(8+Math.floor(i*9/n)).padStart(2,'0')}:${String(Math.floor(i*540/n)%60).padStart(2,'0')}`,{old:1}));}
const chat=id=>D.chats.find(c=>c.id===id);
const msg=id=>D.msgs.find(m=>m.id===id);
const inChat=id=>D.msgs.filter(m=>m.chat===id&&!m.parent);
const replies=id=>D.msgs.filter(m=>m.parent===id);
function chatState(){return{sent:D.sent,deleted:D.deleted,chats:D.chats.map(c=>({id:c.id,name:c.name,muted:!!c.muted,pinned:!!c.pinned,unread:c.unread||0,topic:c.topic})),messages:D.msgs.filter(m=>!m.old).map(m=>({id:m.id,chat:chat(m.chat).name,from:m.from,text:m.text,parent:m.parent||null,quote:m.quote||null,reactions:m.reactions,pinned:!!m.pinned,edited:!!m.edited})),open:V.chat&&chat(V.chat).name};}
function openChat(id){V.chat=id;V.thread=null;V.quote=null;V.edit=null;chat(id).unread=0;render();scrollEnd();const b=$('#box');b&&b.focus();}
function scrollEnd(){const l=$('[data-scroll="msgs"]');if(l)l.scrollTop=l.scrollHeight;}
function typed(v){V.text[V.chat]=v;}
function typedThread(v){V.ttext=v;}
function post(text,o){
  const m=M(V.chat,ME,text,'Wed 09:'+String(20+D.sent.length).padStart(2,'0'),{id:'me'+(D.sent.length+1),...o});
  D.msgs.push(m);D.sent.push({id:m.id,chat:chat(V.chat).name,text,parent:o.parent||null,parentText:o.parent?msg(o.parent).text:null,parentFrom:o.parent?msg(o.parent).from:null,quote:o.quote?msg(o.quote).text:null,forwardedFrom:o.forwardedFrom||null});
}
function sendMsg(){
  const t=($('#box')?.value||'').trim();if(!t)return;
  if(V.edit){commit(()=>{const m=msg(V.edit);m.text=t;m.edited=true;const s=D.sent.find(s=>s.id===m.id);if(s)s.text=t;});V.edit=null;}
  else commit(()=>post(t,V.quote?{quote:V.quote}:{}));
  V.quote=null;V.text[V.chat]='';$('#box').value='';render();scrollEnd();$('#box').focus();
}
function sendThread(){const t=($('#tbox')?.value||'').trim();if(!t||!V.thread)return;commit(()=>post(t,{parent:V.thread}));V.ttext='';$('#tbox').value='';render();$('#tbox').focus();}
function openThread(id){V.thread=id;render();$('#tbox')?.focus();}
function closeThread(){V.thread=null;render();}
function react(arg){const [id,e]=arg.split('|');commit(()=>{const r=msg(id).reactions,l=r[e]||[];r[e]=l.includes(ME)?l.filter(x=>x!==ME):[...l,ME];if(!r[e].length)delete r[e];});}
function reactPick(id,e){menu(e.clientX,e.clientY,REACTS.map(x=>[x,()=>react(id+'|'+x)]));}
function quoteMsg(id){V.quote=id;V.edit=null;render();$('#box').focus();}
function dropQuote(){V.quote=null;V.edit=null;V.text[V.chat]='';render();}
function editMsg(id){V.edit=id;V.text[V.chat]=msg(id).text;render();$('#box').value=msg(id).text;$('#box').focus();}
function deleteMsg(id){const m=msg(id);confirmDlg('Delete message',`Delete "${m.text.slice(0,80)}"? This cannot be undone for other people.`,'Delete',()=>commit(()=>{D.deleted.push({chat:chat(m.chat).name,from:m.from,text:m.text});D.msgs=D.msgs.filter(x=>x.id!==id&&x.parent!==id);}));}
function pinMsg(id){commit(()=>{const m=msg(id);m.pinned=!m.pinned;});}
function forwardMsg(id){const m=msg(id);dialog({title:'Forward message',body:`<div class="form"><label for="fw-to">To</label><select id="fw-to">${D.chats.map(c=>`<option value="${c.id}">${esc(c.name)}</option>`).join('')}</select><label for="fw-note">Add a note</label><input id="fw-note"></div><p class="mut cut" style="margin-top:8px">${esc(m.from)}: ${esc(m.text)}</p>`,ok:'Forward',on:()=>{const to=val('fw-to'),note=val('fw-note'),here=V.chat;commit(()=>{V.chat=to;post((note?note+'\n':'')+m.text,{forwardedFrom:m.from});V.chat=here;});toast('Forwarded to '+chat(to).name);}});}
function msgActions(id,e){
  const m=msg(id);
  menu(e.clientX,e.clientY,[[APP.quoteOnly?'Reply':'Reply in thread',()=>APP.quoteOnly?quoteMsg(id):openThread(m.parent||id)],!APP.quoteOnly&&['Quote',()=>quoteMsg(id)],['React 👍',()=>react(id+'|👍')],['Add reaction…',()=>reactPick(id,e)],'-',['Copy text',()=>{navigator.clipboard?.writeText(m.text).catch(()=>{});toast('Copied');}],['Forward…',()=>forwardMsg(id)],[m.pinned?'Unpin':'Pin',()=>pinMsg(id)],m.from===ME&&['Edit',()=>editMsg(id)],m.from===ME&&['Delete…',()=>deleteMsg(id)]]);
}
function chatActions(id,e){const c=chat(id);menu(e.clientX,e.clientY,[[c.pinned?'Unpin':'Pin to top',()=>commit(()=>chat(id).pinned=!chat(id).pinned)],[c.muted?'Unmute':'Mute',()=>commit(()=>chat(id).muted=!chat(id).muted)],['Mark as read',()=>{chat(id).unread=0;render();}]]);}
function quickSwitch(){dialog({title:'Jump to a conversation',body:`<input id="qs" data-in="qsType" aria-label="Conversation name" style="width:100%"><div id="qs-list" class="scroll" style="max-height:320px;margin-top:8px"></div>`,ok:'Open',on:()=>{const c=qsMatch(val('qs'))[0];if(c)openChat(c.id);},after:()=>qsType('')});}
const qsMatch=q=>D.chats.filter(c=>norm(c.name).includes(norm(q)));
function qsType(q){$('#qs-list').innerHTML=qsMatch(q).slice(0,12).map(c=>`<div class="item" role="option" data-act="qsGo:${c.id}">${esc(c.name)}</div>`).join('');}
function qsGo(id){closeDlg();openChat(id);}
function searchMsgs(v){V.q=v;render();}
function goHit(id){const m=msg(id);V.q='';openChat(m.chat);if(m.parent)openThread(m.parent);const el=document.getElementById('m-'+(m.parent||id));el&&el.scrollIntoView({block:'center'});}
function hits(){const q=V.q.toLowerCase();return D.msgs.filter(m=>(m.text+' '+m.from).toLowerCase().includes(q)).slice(-40).reverse();}
const richText=t=>esc(t).replace(/(^|\s)(@[\w ]{0,12}\w|#[\w-]+)/g,'$1<b>$2</b>').replace(/\n/g,'<br>');
const reactions=m=>Object.entries(m.reactions).map(([e,l])=>`<button class="react ${l.includes(ME)?'on':''}" data-act="react:${m.id}|${e}" title="${esc(l.join(', '))}">${e} ${l.length}</button>`).join('');
function startChat(o){
  app({...o,data:{chats:o.chats,msgs:o.msgs,sent:[],deleted:[]},ui:{chat:o.first,thread:null,q:'',text:{},ttext:'',quote:null,edit:null},state:chatState,title:()=>chat(V.chat).name,keys:{'ctrl+k':quickSwitch}});
  chat(V.chat).unread=0;render();scrollEnd();
}
