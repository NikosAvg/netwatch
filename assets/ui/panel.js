// textContent only: app and host names are not trusted markup.
function el(tag,text,parent,cls){const e=document.createElement(tag);e.textContent=text;if(cls)e.className=cls;parent.append(e);return e}
function render(){
  if(!data.devices) return;
  const links=shown(), trackers=links.filter(l=>l.tracker).length, strangers=data.devices.filter(d=>d.unknown).length;
  document.getElementById('status').textContent=data.error||
    `${at_===null?'':'REPLAY · '}${links.length} destinations${data.demo?' · demo data':''}`;
  badge('connections',trackers,'trackers'); badge('devicesTab',strangers,'unknown devices');
  const list=document.getElementById('list'); list.replaceChildren();
  const rank=l=>l.tracker?0:l.new?1:2;
  for(const l of [...links].sort((a,b)=>rank(a)-rank(b))){
    const row=el('div','',list,'row'+(l.tracker?' tracker':l.new?' new':'')+(picked===l.app?' on':''));
    el('b',`${l.app} ×${l.count}${l.tracker?'  ⚠ TRACKER':l.new?'  ★ NEW':''}`,row);
    el('span',[l.host||l.owner||l.ip,l.country].filter(Boolean).join(' · '),row);
    row.title=[l.port?`${l.proto} ${l.ip}:${l.port}`:l.ip,l.host,l.owner,l.city,l.country].filter(Boolean).join('\n');
    row.onclick=()=>{picked=picked===l.app?null:l.app; picked?openDossier(l.app):closeDossier(); render();timeline()};
  }
  if(!links.length) el('span',at_===null?'no connections right now':'nothing was connected then',list,'row');
  const box=document.getElementById('devices'); box.replaceChildren();
  if(!data.devices.length){
    if(data.mac){
      el('span','macOS hides this list from apps unless you turn on deep scan.',box,'row');
      el('button','turn on deep scan (asks your Mac password)',box).onclick=()=>send('/api/deep','1');
    } else el('span','nothing seen on your local network yet',box,'row');
  }
  for(const d of data.devices){
    const open=openDevice===d.mac, about=(data.identified||{})[d.mac];
    const row=el('div','',box,'row'+(d.unknown?' unknown':'')+(open?' on':''));
    el('b',label(d)+(d.unknown?'  ⚠ UNKNOWN':''),row);
    const short=[d.name?d.ip:'',about?(about.busy?'looking…':about.guess):''].filter(Boolean).join(' · ')||d.mac;
    el('span',open?[d.name?d.ip:'',d.mac].filter(Boolean).join(' · '):short,row);
    row.onclick=()=>{openDevice=open?null:d.mac; render()};
    if(!open) continue;
    if(about&&!about.busy){
      const more=el('div','',row,'about'); el('b',about.guess,more);
      if(about.name) el('span','calls itself '+about.name,more);
      el('span',about.private?'uses a private address, so its maker is hidden':about.maker?'maker: '+about.maker:about.maker_list?'maker not listed':'press update data in Setup to see the maker',more);
      el('span',about.services.length?'answers: '+about.services.join(', '):'answers nothing we tried',more);
    }
    const button=(text,action)=>{const b=el('button',text,row); b.onclick=e=>{e.stopPropagation();action(b)}; return b};
    button(about&&about.busy?'looking…':about?'look again':'what is this?',async b=>{b.textContent='looking…'; b.disabled=true; await send('/api/identify',d.mac)}).disabled=!!(about&&about.busy);
    button('name',()=>rename(d));
    if(d.unknown) button('trust this device',async()=>{await send('/api/trust',d.mac); d.unknown=false; render()});
  }
}
let openDevice=null;
// A red number on a tab says something there needs a look.
function badge(tab,count,what){
  const button=document.querySelector(`#tabs button[data-t="${tab}"]`);
  button.querySelector('b')?.remove();
  if(count) el('b',count,button);
  button.title=count?`${count} ${what}`:'';
}
for(const b of document.querySelectorAll('#tabs button')) b.onclick=()=>{
  document.querySelectorAll('#tabs button').forEach(o=>o.classList.toggle('on',o===b));
  document.querySelectorAll('.tab').forEach(t=>t.classList.toggle('on',t.id===b.dataset.t));
};
async function poll(){
  try{data=await (await fetch('/api/links')).json(); watch(); render()}
  catch(e){document.getElementById('status').textContent='netwatch is not running'}
  setTimeout(poll,2000);
}
// Data each app has moved while Netwatch was running.
let usageDays=1, allApps=false;
const size_=n=>{const u=['B','KB','MB','GB','TB']; let i=0; while(n>=1000&&i<4){n/=1000;i++} return (i&&n<10?n.toFixed(1):Math.round(n))+' '+u[i]};
async function loadUsage(){
  const d=usageDays;
  try{const r=await (await fetch('/api/usage?d='+d)).json(); if(d===usageDays) drawUsage(r)}catch(e){}
}
function drawUsage(r){
  const box=document.getElementById('usage'); box.replaceChildren();
  if(r.error) return void el('span',r.error,box,'row');
  if(!r.apps.length) return void el('span','nothing counted yet',box,'row');
  for(const a of allApps?r.apps:r.apps.slice(0,5)){
    const row=el('div','',box,'row'+(picked===a.app?' on':''));
    el('b',a.app,row); el('span',`↓ ${size_(a.received)}  ↑ ${size_(a.sent)}`,row);
    row.onclick=()=>{picked=picked===a.app?null:a.app; picked?openDossier(a.app):closeDossier(); render(); timeline(); drawUsage(r)};
  }
  if(r.apps.length>5) el('button',allApps?'show fewer':`show all ${r.apps.length}`,box).onclick=()=>{allApps=!allApps;drawUsage(r)};
}
for(const b of document.querySelectorAll('#panel button[data-d]')) b.onclick=()=>{
  usageDays=+b.dataset.d; document.querySelectorAll('#panel button[data-d]').forEach(o=>o.classList.toggle('on',o===b)); loadUsage()};
setInterval(loadUsage,3000); loadUsage();
// Programs waiting for someone to connect to this computer.
let allDoors=false, doorsShown='';
const DOORS={3389:'others can log in and control this computer',22:'others can log in to this computer',445:'others can open shared folders',5900:'others can see and control the screen'};
async function loadDoors(){
  try{const r=await (await fetch('/api/doors')).json(); const now=JSON.stringify([r,allDoors]); if(now!==doorsShown){doorsShown=now;drawDoors(r)}}catch(e){}
}
function drawDoors(r){
  const box=document.getElementById('doors'); box.replaceChildren();
  if(r.error) return void el('span',r.error,box,'row');
  const open=r.doors.filter(d=>d.network), own=r.doors.filter(d=>!d.network);
  if(!open.length) el('span','nothing is open to your network',box,'row');
  for(const d of allDoors?r.doors:open){
    const row=el('div','',box,'row'+(d.network?' open':''));
    el('b',d.app,row); el('span',`port ${d.port} · ${d.network?'your network can reach it':'this computer only'}`,row);
    if(DOORS[d.port]) el('span',DOORS[d.port],row);
  }
  if(own.length) el('button',allDoors?'show only the network ones':`+ ${own.length} for this computer only`,box).onclick=()=>{allDoors=!allDoors;loadDoors()};
}
setInterval(loadDoors,5000); loadDoors();
// Apps, countries and devices seen for the first time.
let newsShown='';
async function loadNews(){
  try{const r=await (await fetch('/api/news')).json(); const now=JSON.stringify([r,(data.devices||[]).map(label)]); if(now!==newsShown){newsShown=now;drawNews(r)}}catch(e){}
}
function drawNews(r){
  const box=document.getElementById('news'); box.replaceChildren();
  if(r.learning) return void el('span','still learning what is usual: this fills in from tomorrow',box,'row');
  const deviceName=mac=>{const d=(data.devices||[]).find(d=>d.mac===mac); return d?label(d):mac};
  const lines=day=>[['apps',day.apps],['countries',day.countries],['devices',day.devices.map(deviceName)]].filter(x=>x[1].length);
  const part=(title,day)=>{
    const found=lines(day); if(!found.length) return false;
    const row=el('div','',box,'row'); if(title) el('b',title,row);
    for(const [kind,values] of found) el('span',`${kind}: ${values.join(', ')}`,row);
    return true;
  };
  if(!part('',r.today)) el('span','nothing new so far',box,'row');
  part('yesterday',r.yesterday);
}
setInterval(loadNews,5000); setTimeout(loadNews,1200);
