const setup=document.getElementById('setup'), send=(url,body)=>fetch(url,{method:'POST',headers:{'X-Netwatch':'1'},body});
let setupOpen=null, shownAs='';
async function loadSetup(){
  try{
    const s=await (await fetch('/api/setup')).json();
    if(setupOpen===null) setupOpen=!s.demo&&!s.databases;
    setup.style.display=setupOpen?'block':'none';
    const state=JSON.stringify(s); if(state!==shownAs){shownAs=state;drawSetup(s)}
  }catch(e){}
  setTimeout(loadSetup,1500);
}
function drawSetup(s){
  setup.replaceChildren(); el('h2','SETUP',setup);
  el('span',s.databases?`location databases ready · ${s.blocklist} tracker domains`:'The map needs location databases (about 150 MB) and a tracker list.',setup);
  const get=el('button',s.downloading?'downloading…':s.databases?'update data':'download data',setup);
  get.disabled=s.downloading||s.demo; get.onclick=()=>send('/api/download');
  if(s.error) el('span','download failed: '+s.error,setup);
  el('span','From DB-IP.com (CC BY 4.0), Disconnect (CC BY-NC-SA 4.0, non-commercial use) and the IEEE list of device makers.',setup);
  if(s.mac){
    el('h2','DEEP SCAN',setup);
    el('span','Shows local devices and the names your apps look up. macOS asks for your password; it stays on until you quit Netwatch.',setup);
    const deep=el('button',s.deep_starting?'waiting for password…':s.deep?'turn off deep scan':'turn on deep scan',setup);
    deep.disabled=s.deep_starting||s.demo; deep.onclick=()=>send('/api/deep',s.deep?'0':'1');
    if(s.deep) el('span','deep scan is on',setup);
    if(s.deep_error) el('span','not started: '+s.deep_error,setup);
  }
  for(const [key,text] of [['notify','notifications for trackers and unknown devices'],['names','look up host names (asks your DNS server)']]){
    const label=el('label','',setup), box=el('input','',label); box.type='checkbox'; box.checked=s[key];
    label.append(' '+text); box.onchange=()=>send('/api/settings',`${key}=${box.checked?1:0}`);
  }
  el('span','your location (latitude, longitude), where the arcs start:',setup);
  const home=el('input','',setup); home.value=s.home.join(', ');
  el('button','set location',setup).onclick=async()=>{const r=await send('/api/settings','home='+home.value); if(!r.ok) home.value='not a valid location'};
  el('span','data folder: '+s.data,setup);
}
document.getElementById('setupBtn').onclick=()=>{setupOpen=!setupOpen;closeDossier();setup.style.display=setupOpen?'block':'none'};
loadSetup();
for(const [id,on] of [['globeBtn',false],['radarBtn',true]]) document.getElementById(id).onclick=()=>{
  radar=on; if(on) document.querySelector('#tabs button[data-t="devicesTab"]').click(); document.getElementById('globeBtn').classList.toggle('on',!on); document.getElementById('radarBtn').classList.toggle('on',on)};
async function loadPast(){
  const h=hours;
  try{const r=await (await fetch('/api/history?h='+h)).json(); if(h===hours){past=r;timeline()}}catch(e){}
}
for(const b of document.querySelectorAll('#time button[data-h]')) b.onclick=()=>{
  hours=+b.dataset.h; document.querySelectorAll('#time button[data-h]').forEach(o=>o.classList.toggle('on',o===b)); loadPast()};
addEventListener('resize',timeline);
setInterval(loadPast,5000); loadPast();
fetch('/dots.json').then(r=>r.json()).then(d=>dots=d.map(p=>vec(...p)));
poll(); requestAnimationFrame(draw);
