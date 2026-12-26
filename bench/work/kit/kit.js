'use strict';
window.__errs=[];addEventListener('error',e=>window.__errs.push(e.message));
const $=(s,r=document)=>r.querySelector(s), $$=(s,r=document)=>[...r.querySelectorAll(s)];
const norm=s=>String(s??'').toLowerCase().replace(/[^\p{L}\p{N}]+/gu,'');
const esc=s=>String(s??'').replace(/[&<>"]/g,c=>({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;'}[c]));
const clone=x=>JSON.parse(JSON.stringify(x));
const money=(n,c='$')=>(n<0?'-':'')+c+Math.abs(n).toLocaleString('en-US',{minimumFractionDigits:2,maximumFractionDigits:2});
const rng=seed=>()=>(seed=(seed*48271)%2147483647)/2147483647;
const pick=(r,a)=>a[Math.floor(r()*a.length)];
const hue=s=>`hsl(${[...String(s)].reduce((a,c)=>a*31+c.charCodeAt(0),7)%360} 45% 42%)`;
const avatar=n=>`<span class="av" style="background:${hue(n)}" aria-hidden="true">${esc(n.split(' ').map(w=>w.replace(/[^\p{L}\p{N}]/gu,'')[0]).filter(Boolean).slice(0,2).join(''))}</span>`;
const plain=o=>o&&typeof o==='object'&&!Array.isArray(o);
function merge(a,b){
  if(b===undefined)return a;
  if(Array.isArray(a)&&plain(b)){let r=a.slice();if(b.patch)r=r.map(x=>b.patch[x.id]?merge(x,b.patch[x.id]):x);if(b['-'])r=r.filter(x=>!b['-'].includes(x.id));return r.concat(b['+']||[]);}
  if(plain(a)&&plain(b)){const r={...a};for(const k in b)r[k]=merge(a[k],b[k]);return r;}
  return b;
}
const START=(()=>{const h=location.hash;if(!h.startsWith('#start='))return{};try{return JSON.parse(decodeURIComponent(h.slice(7)));}catch(e){console.error(e);return{};}})();
const P={search:'M11 4a7 7 0 1 0 0 14 7 7 0 0 0 0-14zM16 16l5 5',plus:'M12 5v14M5 12h14',x:'M6 6l12 12M18 6L6 18',trash:'M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13',reply:'M10 6l-6 6 6 6M4 12h10a6 6 0 0 1 6 6',forward:'M14 6l6 6-6 6M20 12H10a6 6 0 0 0-6 6',archive:'M3 4h18v5H3zM5 9v11h14V9M10 13h4',star:'M12 3l2.7 5.8 6.3.7-4.7 4.3 1.3 6.2-5.6-3.2-5.6 3.2 1.3-6.2L3 9.5l6.3-.7z',clip:'M20 11l-8.5 8.5a5 5 0 0 1-7-7L13 4a3.3 3.3 0 0 1 4.7 4.7l-8.6 8.5a1.6 1.6 0 0 1-2.3-2.3L14 8',send:'M4 4l17 8-17 8 3-8zM7 12h8',tag:'M3 3h8l10 10-8 8L3 11zM8 8h.01',more:'M5 12h.01M12 12h.01M19 12h.01',down:'M6 9l6 6 6-6',right:'M9 6l6 6-6 6',left:'M15 6l-6 6 6 6',gear:'M12 9a3 3 0 1 0 0 6 3 3 0 0 0 0-6zM12 2v3M12 19v3M2 12h3M19 12h3M5 5l2 2M17 17l2 2M19 5l-2 2M7 17l-2 2',undo:'M9 7L4 12l5 5M4 12h10a6 6 0 0 1 6 6',redo:'M15 7l5 5-5 5M20 12H10a6 6 0 0 0-6 6',copy:'M9 9h11v11H9zM5 15H4V4h11v1',download:'M12 4v11M7 11l5 5 5-5M5 20h14',filter:'M3 5h18l-7 8v6l-4-2v-4z',sort:'M7 4v16M3 8l4-4 4 4M17 20V4M13 16l4 4 4-4',play:'M7 4l13 8-13 8z',pause:'M7 4v16M17 4v16',cut:'M6 4a3 3 0 1 0 0 6 3 3 0 0 0 0-6zM6 14a3 3 0 1 0 0 6 3 3 0 0 0 0-6zM8.5 8.5L20 19M8.5 15.5L20 5',cursor:'M5 3l14 7-6 2-2 7z',square:'M4 5h16v14H4z',circle:'M12 4a8 8 0 1 0 0 16 8 8 0 0 0 0-16z',diamond:'M12 3l9 9-9 9-9-9z',arrow:'M5 19L19 5M9 5h10v10',text:'M5 6V4h14v2M12 4v16M9 20h6',pencil:'M4 20l1-4L16 5l3 3L8 19zM14 7l3 3',zin:'M11 4a7 7 0 1 0 0 14 7 7 0 0 0 0-14zM16 16l5 5M8 11h6M11 8v6',zout:'M11 4a7 7 0 1 0 0 14 7 7 0 0 0 0-14zM16 16l5 5M8 11h6',group:'M3 3h10v10H3zM11 11h10v10H11z',lock:'M6 11h12v10H6zM8 11V8a4 4 0 0 1 8 0v3',eye:'M2 12s4-7 10-7 10 7 10 7-4 7-10 7S2 12 2 12zM12 9a3 3 0 1 0 0 6 3 3 0 0 0 0-6z',bell:'M6 16V11a6 6 0 0 1 12 0v5l2 2H4zM10 21h4',phone:'M5 4h4l2 5-3 2a11 11 0 0 0 5 5l2-3 5 2v4a2 2 0 0 1-2 2A17 17 0 0 1 3 6a2 2 0 0 1 2-2z',video:'M3 6h12v12H3zM15 10l6-4v12l-6-4',smile:'M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18zM8 14a5 5 0 0 0 8 0M9 9h.01M15 9h.01',check:'M4 12l5 5L20 6',hash:'M9 3L7 21M17 3l-2 18M4 8h17M3 16h17',users:'M9 4a4 4 0 1 0 0 8 4 4 0 0 0 0-8zM2 21a7 7 0 0 1 14 0M17 5a3.5 3.5 0 0 1 0 7M18 15a6 6 0 0 1 4 6',al:'M4 3v18M8 7h12M8 16h7',ac:'M12 3v18M5 7h14M8 16h8',ar:'M20 3v18M4 7h12M9 16h7',at:'M3 4h18M7 8v12M16 8v7',am:'M3 12h18M7 5v14M16 8v8',ab:'M3 20h18M7 4v12M16 9v7',dh:'M3 3v18M21 3v18M10 7h4v10h-4z',dv:'M3 3h18M3 21h18M7 10h10v4H7z'};
const ic=n=>`<svg class="ic" viewBox="0 0 24 24" aria-hidden="true"><path d="${P[n]||''}"/></svg>`;
const ib=(icon,act,title,extra='')=>`<button class="flat" data-act="${act}" title="${title}" ${extra}>${ic(icon)}</button>`;
let D={}, V={}, APP=null, UNDO=[], REDO=[], SEQ=0;
const uid=p=>p+(++SEQ)+'u';   // never reused, also after a delete or an undo
function app(o){
  APP=o; D=merge(clone(o.data),START); V=merge(o.ui||{},START.ui);
  window.dive={name:o.name,state:()=>clone(o.state?o.state():D)};
  for(const id of ['app','layer','toasts'])if(!document.getElementById(id))document.body.insertAdjacentHTML('beforeend',`<div id="${id}"></div>`);
  render();
}
function render(){
  const root=$('#app'), keep={}; $$('[data-scroll]',root).forEach(e=>keep[e.dataset.scroll]=[e.scrollLeft,e.scrollTop]);
  const f=document.activeElement, fid=f&&root.contains(f)&&f.id, s=fid&&f.selectionStart, t=fid&&f.selectionEnd;
  root.innerHTML=APP.view();
  $$('[data-scroll]',root).forEach(e=>{const k=keep[e.dataset.scroll];if(k){e.scrollLeft=k[0];e.scrollTop=k[1];}});
  if(fid){const e=document.getElementById(fid);if(e){e.focus({preventScroll:true});try{e.setSelectionRange(s,t);}catch{}}}
  document.title=APP.name+(APP.title?' | '+APP.title():'');
  APP.after&&APP.after();
}
function commit(fn){UNDO.push(JSON.stringify(D));if(UNDO.length>100)UNDO.shift();REDO=[];fn&&fn(D);render();}
function undo(){if(!UNDO.length)return;REDO.push(JSON.stringify(D));D=JSON.parse(UNDO.pop());render();}
function redo(){if(!REDO.length)return;UNDO.push(JSON.stringify(D));D=JSON.parse(REDO.pop());render();}
function file(name,text){const a=document.createElement('a');a.href=URL.createObjectURL(new Blob([text]));a.download=name;a.click();}
function toast(msg,undoable){const t=document.createElement('div');t.className='toast';t.setAttribute('role','status');t.innerHTML=`<span>${esc(msg)}</span>`+(undoable?'<button>Undo</button>':'');if(undoable)t.lastChild.onclick=()=>{undo();t.remove();};$('#toasts').append(t);setTimeout(()=>t.remove(),5000);}
let DLG=null;
function dialog(o){
  DLG=o; closeMenu();
  $('#layer').innerHTML=`<div class="veil"><div class="dlg" role="dialog" aria-modal="true" aria-label="${esc(o.title)}" ${o.width?`style="width:${o.width}px"`:''}><header><h2>${esc(o.title)}</h2><span class="sp"></span>${ib('x','closeDlg','Close')}</header><section>${o.body}</section>${o.ok||o.cancel!==null?`<footer>${o.extra||''}${o.cancel===null?'':`<button data-act="closeDlg">${o.cancel||'Cancel'}</button>`}${o.ok?`<button class="pri" data-act="dlgOk">${o.ok}</button>`:''}</footer>`:''}</div></div>`;
  const first=$('#layer input:not([type=checkbox]),#layer textarea,#layer select'); first&&first.focus(); o.after&&o.after();
}
function closeDlg(){DLG=null;$('#layer').innerHTML='';}
function dlgOk(){if(!DLG)return;const d=DLG;if(d.on&&d.on()===false)return;if(DLG===d)closeDlg();}
const confirmDlg=(title,msg,ok,fn)=>dialog({title,body:`<p>${esc(msg)}</p>`,ok,on:fn});
const val=id=>{const e=document.getElementById(id);return e?(e.type==='checkbox'?e.checked:e.value):undefined;};
function set(id,v){const e=document.getElementById(id);if(!e)throw new Error('no field '+id);if(e.type==='checkbox')e.checked=!!v;else e.value=v;e.dispatchEvent(new Event('input',{bubbles:true}));e.dispatchEvent(new Event('change',{bubbles:true}));}
function invalid(id,msg){const e=document.getElementById(id);if(!e)return false;e.classList.add('invalid');let n=e.parentElement.querySelector(`.err[data-for="${id}"]`);if(!n){n=document.createElement('div');n.className='err';n.dataset.for=id;e.after(n);}n.textContent=msg;return false;}
let MENU=null;
function menu(x,y,items){
  closeMenu(); const m=document.createElement('div'); m.className='menu'; m.setAttribute('role','menu');
  items.filter(Boolean).forEach(it=>{if(it==='-'){m.append(document.createElement('hr'));return;}const [label,fn,key,off]=it;const b=document.createElement('button');b.setAttribute('role','menuitem');b.innerHTML=`<span>${esc(label)}</span><span class="mut">${esc(key||'')}</span>`;b.disabled=!!off;b.onclick=()=>{closeMenu();fn();};m.append(b);});
  document.body.append(m); m.style.left=Math.min(x,innerWidth-m.offsetWidth-4)+'px'; m.style.top=Math.min(y,innerHeight-m.offsetHeight-4)+'px'; MENU=m;
}
function closeMenu(){MENU&&MENU.remove();MENU=null;}
function menubar(name,e,el){const r=el.getBoundingClientRect();menu(r.left,r.bottom+2,APP.menus[name]());}
const menuBar=brand=>`<div class="top" role="menubar"><b>${brand}</b>${Object.keys(APP.menus).map(m=>`<button class="flat" role="menuitem" data-act="menubar:${m}">${m}</button>`).join('')}<span class="sp"></span>${APP.right?APP.right():''}</div>`;
function run(spec,e,el){const i=spec.indexOf(':');const fn=window[i<0?spec:spec.slice(0,i)];if(fn)fn(i<0?el.value:spec.slice(i+1),e,el);else console.error('no action '+spec);}
function on(type,attr,pre){document.addEventListener(type,e=>{const el=e.target.closest&&e.target.closest(`[data-${attr}]`);if(!el||el.disabled)return;if(pre)e.preventDefault();run(el.dataset[attr],e,el);});}
on('click','act');
// the first listener often draws the part anew that was clicked, and what is no longer on the page gets no dblclick
document.addEventListener('click',e=>{const el=e.detail===2&&e.target.closest&&e.target.closest('[data-dbl]');if(el&&!el.disabled)run(el.dataset.dbl,e,el);});
on('contextmenu','ctx',true);on('input','in');on('change','change');on('mousedown','down');
document.addEventListener('contextmenu',e=>{if(!e.target.closest('input,textarea'))e.preventDefault();});
document.addEventListener('mousedown',e=>{if(MENU&&!MENU.contains(e.target))closeMenu();},true);
document.addEventListener('keydown',e=>{
  if(e.key==='Escape'){if(MENU)return closeMenu();if(DLG)return closeDlg();}
  const typing=e.target.matches('input,textarea,select,[contenteditable]')&&!['checkbox','radio','range','color'].includes(e.target.type);
  if(e.key==='Enter'&&e.target.dataset.enter&&!e.shiftKey){e.preventDefault();return run(e.target.dataset.enter,e,e.target);}
  if(e.key==='Enter'&&DLG&&e.target.matches('input')){e.preventDefault();return dlgOk();}
  const k=(e.ctrlKey||e.metaKey?'ctrl+':'')+(e.shiftKey?'shift+':'')+(e.altKey?'alt+':'')+(e.key===' '?'space':e.key.toLowerCase());
  const f=APP&&APP.keys&&APP.keys[k];
  if(f&&(!typing||k==='ctrl+enter'||k==='ctrl+s'||k==='ctrl+k')&&!(DLG&&k!=='ctrl+enter')){e.preventDefault();f(e);}
  else if(!typing&&!DLG&&(k==='ctrl+z'||k==='ctrl+y'||k==='ctrl+shift+z')){e.preventDefault();k==='ctrl+z'?undo():redo();}
});
addEventListener('resize',()=>APP&&APP.after&&APP.after());
function drag(e,move,up){const sx=e.clientX,sy=e.clientY;const m=ev=>{if(!(ev.buttons&1))return u(ev);move&&move(ev.clientX-sx,ev.clientY-sy,ev);};const u=ev=>{removeEventListener('mousemove',m);removeEventListener('mouseup',u);up&&up(ev.clientX-sx,ev.clientY-sy,ev);};addEventListener('mousemove',m);addEventListener('mouseup',u);}
function cvs(id){const c=document.getElementById(id);if(!c)return null;const w=c.clientWidth,h=c.clientHeight,r=devicePixelRatio||1;c.width=w*r;c.height=h*r;const g=c.getContext('2d');g.scale(r,r);g.font='12px "Segoe UI",sans-serif';return{c,g,w,h};}
const at=(e,el)=>{const r=el.getBoundingClientRect();return[e.clientX-r.left,e.clientY-r.top];};
const rect=el=>{if(!el)return null;const r=el.getBoundingClientRect();return r.width&&r.bottom>0&&r.top<innerHeight?{x:r.left,y:r.top,w:r.width,h:r.height}:null;};
const rects=(sel)=>$$(sel).map(rect).filter(Boolean);
