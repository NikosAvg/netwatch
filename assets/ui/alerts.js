// Intrusion alerts: whatever is there on the first load is not news.
let known_=null, audio=null;
function watch(){
  const items=[...data.links.filter(l=>l.tracker).map(l=>[`t|${l.app}|${l.tracker}`,`${l.app} → ${l.tracker}`]),
               ...data.devices.filter(d=>d.unknown).map(d=>['d|'+d.mac,'unknown device '+d.ip])];
  if(known_===null){known_=new Set(items.map(i=>i[0]));return}
  const fresh=items.filter(i=>!known_.has(i[0])); fresh.forEach(i=>known_.add(i[0]));
  if(fresh.length) intrusion(fresh[0][1]+(fresh.length>1?` (+${fresh.length-1})`:''));
}
function intrusion(text){
  const a=document.getElementById('alarm'); a.textContent='⚠ INTRUSION // '+text;
  a.className=''; document.body.classList.remove('hit'); void a.offsetWidth; a.className='on'; document.body.classList.add('hit');
  clearTimeout(a.hide); a.hide=setTimeout(()=>a.className='',5000);
  if(audio) [0,.14,.28].forEach((w,i)=>{const o=audio.createOscillator(), v=audio.createGain(), at=audio.currentTime+w;
    o.type='square'; o.frequency.value=i%2?520:880; v.gain.setValueAtTime(.06,at); v.gain.exponentialRampToValueAtTime(.001,at+.12);
    o.connect(v).connect(audio.destination); o.start(at); o.stop(at+.13)});
}
document.getElementById('soundBtn').onclick=e=>{
  if(audio){audio.close();audio=null}else audio=new AudioContext();
  e.target.textContent=audio?'SOUND ON':'SOUND OFF'; e.target.classList.toggle('on',!!audio);
};
