const cv=document.getElementById('globe'), g=cv.getContext('2d'), RAD=Math.PI/180;
let dots=[], data={home:[39.62,19.92],links:[]}, spin=null, tilt=25*RAD, drag=null, idle=0, picked=null, last=0;
function size(){const d=devicePixelRatio||1;cv.width=innerWidth*d;cv.height=innerHeight*d;g.setTransform(d,0,0,d,0,0)}
addEventListener('resize',size); size();
// Where each line was drawn this frame, so a click can find it.
let hits=[], sel=null, downAt=[0,0];
const keyOf=l=>`${l.app}|${l.ip}|${l.port}`;
function lineAt(x,y){
  let best=null, near=9;
  for(const h of hits) for(let i=1;i<h.pts.length;i++){
    const [a,b]=[h.pts[i-1],h.pts[i]]; if(!a||!b) continue;
    const dx=b[0]-a[0], dy=b[1]-a[1], k=Math.max(0,Math.min(1,((x-a[0])*dx+(y-a[1])*dy)/(dx*dx+dy*dy||1)));
    const d=Math.hypot(x-a[0]-k*dx,y-a[1]-k*dy); if(d<near){near=d;best=h.l}
  }
  return best;
}
cv.onpointerdown=e=>{downAt=[e.clientX,e.clientY];drag=[e.clientX,e.clientY];cv.setPointerCapture(e.pointerId)};
cv.onpointerup=()=>{drag=null;idle=performance.now()};
cv.onpointermove=e=>{if(!drag){
  const over=!radar&&lineAt(e.clientX,e.clientY); cv.style.cursor=over?'pointer':'grab';
  if(over) idle=performance.now(); return}spin+=(e.clientX-drag[0])*.005;tilt=Math.max(-1.4,Math.min(1.4,tilt+(e.clientY-drag[1])*.005));drag=[e.clientX,e.clientY]};
// Unit vector for a place; view() turns it toward the camera (z points at you).
const vec=(lon,lat)=>[Math.cos(lat*RAD)*Math.sin(lon*RAD),Math.sin(lat*RAD),Math.cos(lat*RAD)*Math.cos(lon*RAD)];
function view([x,y,z]){
  const c=Math.cos(spin), s=Math.sin(spin), x1=x*c+z*s, z1=z*c-x*s, ct=Math.cos(tilt), st=Math.sin(tilt);
  return [x1, y*ct-z1*st, z1*ct+y*st];
}
// Great circle from a to b, lifted above the surface in the middle.
function arc(a,b,k){
  const dot=Math.max(-1,Math.min(1,a[0]*b[0]+a[1]*b[1]+a[2]*b[2])), w=Math.acos(dot)||1e-6, s=Math.sin(w)||1e-6;
  const p=Math.sin((1-k)*w)/s, q=Math.sin(k*w)/s, h=1+Math.sin(Math.PI*k)*(.06+w*.1);
  return [0,1,2].map(i=>(a[i]*p+b[i]*q)*h);
}
let radar=false, at_=null, playing=null, blips=[];
// What the globe and list show: now, or the moment being replayed.
function shown(){
  if(at_===null||!past) return data.links;
  return past.sessions.filter(s=>s.start<=at_&&s.end>=at_).map(s=>({...past.places[s.ip],app:s.app,ip:s.ip,
    host:s.who===s.ip?null:s.who,tracker:s.tracker,new:s.new,count:1,proto:'',port:''}));
}
const hash=s=>[...s].reduce((h,c)=>Math.imul(h^c.charCodeAt(0),16777619)>>>0,2166136261);
const label=d=>d.name||d.ip;
function drawRadar(t,cx,cy,R){
  g.strokeStyle='#7df9ff44'; g.lineWidth=1;
  for(let k=1;k<=4;k++){g.beginPath();g.arc(cx,cy,R*k/4,0,7);g.stroke()}
  g.beginPath();g.moveTo(cx-R,cy);g.lineTo(cx+R,cy);g.moveTo(cx,cy-R);g.lineTo(cx,cy+R);g.stroke();
  const sweep=(t/3500*2*Math.PI)%(2*Math.PI);
  for(let k=0;k<30;k++){g.fillStyle=`rgba(125,249,255,${.12*(1-k/30)})`;g.beginPath();g.moveTo(cx,cy);g.arc(cx,cy,R,sweep-(k+1)*.03,sweep-k*.03);g.closePath();g.fill()}
  blips=(data.devices||[]).map(d=>{
    const router=d.ip.endsWith('.1'), h=hash(d.mac), a=(h%3600)/3600*2*Math.PI, r=router?0:R*(.3+((h>>>12)%60)/100);
    const x=cx+Math.cos(a)*r, y=cy+Math.sin(a)*r, since=((sweep-a)%(2*Math.PI)+2*Math.PI)%(2*Math.PI);
    const color=d.unknown?'#ff3355':router?'#ffd23f':'#7df9ff';
    g.globalAlpha=Math.max(.35,1-since/5); g.fillStyle=g.shadowColor=color; g.shadowBlur=14;
    g.beginPath();g.arc(x,y,d.unknown?6+2*Math.sin(t/150):5,0,7);g.fill();
    g.globalAlpha=1; g.shadowBlur=0; g.fillText(label(d)+(router&&!d.name?' (router?)':''),x+10,y+4);
    return {d,x,y};
  });
  if(!blips.length){g.fillStyle='#7d8bb0';g.fillText('no devices seen',cx+10,cy-8)}
}
// Our own box: the Mac app's web view does not show the browser's prompt().
function rename(d){
  const box=document.getElementById('naming'); box.replaceChildren(); box.style.display='block';
  el('b','Name for '+d.ip,box); el('span',d.mac+' · leave empty to remove',box);
  const input=el('input','',box); input.value=d.name||''; input.maxLength=32;
  const close=()=>box.style.display='none';
  const save=async()=>{const name=input.value.trim(); close();
    await fetch('/api/name',{method:'POST',headers:{'X-Netwatch':'1'},body:d.mac+'\n'+name}); d.name=name||null; render()};
  el('button','save',box).onclick=save; el('button','cancel',box).onclick=close;
  input.onkeydown=e=>{if(e.key==='Enter')save(); if(e.key==='Escape')close()}; input.focus();
}
// What the common ports are for.
const PORTS={22:'remote login (SSH)',25:'sending mail',53:'name lookups (DNS)',80:'web traffic that is NOT encrypted',123:'clock synchronisation',
  443:'encrypted web traffic (HTTPS)',465:'sending mail, encrypted',587:'sending mail',853:'encrypted name lookups',993:'reading mail, encrypted (IMAP)',
  995:'reading mail, encrypted (POP3)',3478:'voice or video call setup',5223:'push notifications',5228:'push notifications (Google)'};
function describeLine(l){
  setupOpen=false; setup.style.display='none';
  sel=keyOf(l); doss.dataset.app=''; doss.style.display='block'; doss.replaceChildren();
  el('b',`CONNECTION // ${l.app}`,doss); el('button',' close ',doss).onclick=()=>{sel=null;closeDossier()};
  const who=l.owner||l.host||l.ip, where=[l.city,l.country].filter(Boolean).join(', ');
  el('span',`${l.app} is connected to ${who}${where?', around '+where:''}.`,doss);
  const part=(title,text)=>{el('h2',title,doss); el('span',text,doss)};
  if(l.tracker) part('⚠ TRACKER',`Matches "${l.tracker}" on the tracker list: a service used for ads, analytics or fingerprinting.`);
  if(l.new) part('★ NEW',`First time ${l.app} has reached this company since Netwatch started watching.`);
  if(l.host) part('NAME',l.host);
  part('ADDRESS',l.port?`${l.ip} · port ${l.port}`:l.ip);
  if(l.port) part('USED FOR',(PORTS[l.port]||'no common use known for this port')+(l.proto==='UDP'&&l.port===443?', over HTTP/3':''));
  if(l.proto) part('PROTOCOL',l.proto==='UDP'?'UDP: fast, no delivery guarantee (video, calls, HTTP/3)':'TCP: reliable, ordered delivery');
  if(l.count>1) part('SOCKETS',`${l.count} open at once`);
  el('button','open the app dossier',doss).onclick=()=>{sel=null;picked=l.app;openDossier(l.app);render();timeline()};
}
cv.onclick=e=>{
  if(Math.hypot(e.clientX-downAt[0],e.clientY-downAt[1])>4) return;
  if(!radar){const l=lineAt(e.clientX,e.clientY); if(l) describeLine(l); return}
  const b=blips.find(b=>Math.hypot(b.x-e.clientX,b.y-e.clientY)<14); if(b) rename(b.d)};
function draw(t){
  if(playing!==null){at_=playing.from+(t-(playing.t0??=t))/30000*(playing.to-playing.from); if(at_>=playing.to){playing=null;live()} else if(t-(playing.drawn||0)>200){playing.drawn=t;timeline();render()}}
  if(spin===null) spin=-data.home[1]*RAD;
  if(!drag && !sel && t-idle>4000) spin+=Math.min(t-last,50)*.00006; last=t;
  const w=Math.max(innerWidth-334,300), free=innerHeight-document.getElementById('time').offsetHeight-12, cx=w/2, cy=free/2, R=Math.min(w,free)*.38;
  const at=v=>[cx+v[0]*R,cy-v[1]*R], seen=v=>v[2]>0||Math.hypot(v[0],v[1])>1;
  g.fillStyle='#05060d'; g.fillRect(0,0,innerWidth,innerHeight);
  if(radar){drawRadar(t,cx,cy,R); requestAnimationFrame(draw); return}
  const halo=g.createRadialGradient(cx,cy,R*.9,cx,cy,R*1.3);
  halo.addColorStop(0,'#2f6bff44'); halo.addColorStop(1,'#2f6bff00');
  g.fillStyle=halo; g.beginPath(); g.arc(cx,cy,R*1.3,0,7); g.fill();
  g.fillStyle='#070b1c'; g.beginPath(); g.arc(cx,cy,R,0,7); g.fill();
  for(const d of dots){const v=view(d); if(v[2]<0)continue; const [x,y]=at(v);
    g.fillStyle=`rgba(80,160,255,${.25+.75*v[2]})`; g.fillRect(x-1,y-1,2,2)}
  const home=vec(data.home[1],data.home[0]);
  hits=[];
  shown().forEach((l,i)=>{
    if(l.lat==null) return;
    const end=vec(l.lon,l.lat), color=l.tracker?'#ff3355':l.new?'#ffd23f':l.proto==='UDP'?'#7df9ff':'#ff2bd6';
    g.globalAlpha=(sel?sel!==keyOf(l):picked&&picked!==l.app)?.12:1;
    g.strokeStyle=g.shadowColor=color; g.shadowBlur=10; g.lineWidth=l.tracker?2.5:1.2; g.beginPath();
    let pen=false; const pts=[]; hits.push({l,pts});
    for(let n=0;n<=48;n++){const v=view(arc(home,end,n/48)); pts.push(seen(v)?at(v):null); if(seen(v)){pen?g.lineTo(...at(v)):g.moveTo(...at(v));pen=true}else pen=false}
    g.stroke();
    const p=view(arc(home,end,(t/2000+i*.17)%1));
    if(seen(p)){g.fillStyle='#fff';g.beginPath();g.arc(...at(p),2.5,0,7);g.fill()}
    const e=view(end);
    if(e[2]>0){g.fillStyle=color;g.beginPath();g.arc(...at(e),l.tracker?3+2*Math.sin(t/150):3,0,7);g.fill();
      if(picked===l.app){g.fillText(l.city||l.country||l.ip,at(e)[0]+8,at(e)[1])}}
    g.shadowBlur=0; g.globalAlpha=1;
  });
  const h=view(home);
  if(h[2]>0){g.fillStyle=g.shadowColor='#7df9ff';g.shadowBlur=16;g.beginPath();g.arc(...at(h),5,0,7);g.fill();g.shadowBlur=0}
  requestAnimationFrame(draw);
}
