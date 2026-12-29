const tl=document.getElementById('timeline'), LANE=14, LEFT=130;
let past=null, hours=1, bars=[];
function timeline(){
  if(!past)return;
  const apps=[...new Set(past.sessions.map(s=>s.app))].sort();
  const W=tl.parentElement.clientWidth, H=Math.max(apps.length,1)*LANE+14, d=devicePixelRatio||1, c=tl.getContext('2d');
  tl.width=W*d; tl.height=H*d; c.setTransform(d,0,0,d,0,0); c.font='11px ui-monospace,Menlo,monospace';
  const x=t=>LEFT+(Math.max(t,past.from)-past.from)/(past.to-past.from)*(W-LEFT);
  // Dark = netwatch was not running; lighter = recording.
  c.fillStyle='#00000066'; c.fillRect(LEFT,0,W-LEFT,H-14);
  c.fillStyle='#101a3a'; for(const [a,b] of past.running) c.fillRect(x(a),0,Math.max(x(b)-x(a),1),H-14);
  bars=[];
  apps.forEach((a,i)=>{c.globalAlpha=picked&&picked!==a?.25:1; c.fillStyle='#7d8bb0'; c.fillText(a.slice(0,19),0,i*LANE+11)});
  // Trackers are drawn last so nothing hides them.
  for(const s of [...past.sessions].sort((a,b)=>a.tracker-b.tracker||a.new-b.new)){
    const y=apps.indexOf(s.app)*LANE+2, a=x(s.start), w=Math.max(x(s.end)-a,2);
    c.globalAlpha=picked&&picked!==s.app?.2:1;
    c.fillStyle=s.tracker?'#ff3355':s.new?'#ffd23f':'#ff2bd6'; c.fillRect(a,y,w,LANE-4);
    bars.push({s,x:a,y,w});
  }
  c.globalAlpha=1;
  if(at_!==null){c.fillStyle='#fff';c.fillRect(x(at_),0,2,H-14)}
  c.fillStyle='#7d8bb0';
  const stamp=t=>new Date(t*1000).toLocaleString([],hours>24?{weekday:'short',hour:'2-digit'}:{hour:'2-digit',minute:'2-digit'});
  for(let k=0;k<=4;k++){c.textAlign=k===0?'left':k===4?'right':'center';c.fillText(stamp(past.from+k*(past.to-past.from)/4),LEFT+k*(W-LEFT)/4,H-3)}
  c.textAlign='left';
}
const barAt=e=>bars.findLast(b=>e.offsetX>=b.x-1&&e.offsetX<=b.x+b.w+1&&e.offsetY>=b.y&&e.offsetY<=b.y+LANE-4);
tl.onmousemove=e=>{const b=barAt(e); if(!b)return; const s=b.s, at=t=>new Date(t*1000).toLocaleTimeString();
  document.getElementById('tip').textContent=`${s.app} → ${s.who} (${s.ip})  ${at(s.start)} – ${at(s.end)}${s.tracker?'  ⚠ TRACKER':''}`};
function live(){at_=null;playing=null;document.getElementById('clock').textContent='';timeline();render()}
function seek(t){
  at_=Math.max(past.from,Math.min(past.to,t));
  document.getElementById('clock').textContent=' ⏪ '+new Date(at_*1000).toLocaleString();
  timeline(); render();
}
const timeAt=x=>past.from+(x-LEFT)/(tl.clientWidth-LEFT)*(past.to-past.from);
let press=null;
tl.onpointerdown=e=>{press={x:e.offsetX,moved:false};tl.setPointerCapture(e.pointerId)};
tl.addEventListener('pointermove',e=>{if(press&&past&&(press.moved||=Math.abs(e.offsetX-press.x)>4)){playing=null;seek(timeAt(e.offsetX))}});
tl.onpointerup=e=>{
  const was=press; press=null; if(!was||was.moved||!past) return;
  const b=barAt(e);
  if(b){picked=picked!==b.s.app?b.s.app:null; picked?openDossier(picked):closeDossier(); render(); timeline()}
  else if(e.offsetX>LEFT){playing=null;seek(timeAt(e.offsetX))}
  else{picked=null;closeDossier();render();timeline()}
};
document.getElementById('live').onclick=live;
document.getElementById('play').onclick=()=>{if(!past)return; playing={from:past.from,to:past.to}; seek(past.from)};

const doss=document.getElementById('dossier');
function closeDossier(){sel=null; doss.style.display='none'; doss.dataset.app=''}
async function openDossier(app){
  sel=null;
  setupOpen=false; setup.style.display='none'; doss.dataset.app=app; doss.style.display='block'; doss.replaceChildren(); el('b','opening dossier: '+app,doss);
  const d=await (await fetch('/api/dossier',{method:'POST',headers:{'X-Netwatch':'1'},body:app})).json();
  if(doss.dataset.app!==app) return;
  doss.replaceChildren(); el('b','DOSSIER // '+d.app,doss); el('button',' close ',doss).onclick=()=>{picked=null;closeDossier();render();timeline()};
  const part=(title,lines)=>{el('h2',title,doss); (lines.length?lines:['none recorded']).forEach(x=>el('span',x,doss))};
  part('SIGNED BY',[d.signer]); part('PROGRAM',d.path?[d.path]:[]);
  part('SEEN',d.first?[`first ${new Date(d.first*1000).toLocaleString()}`,`about ${Math.ceil(d.seconds/60)} min of connections`]:[]);
  part('TRACKERS',d.trackers); part('COUNTRIES',d.countries); part('COMPANIES',d.companies);
}

