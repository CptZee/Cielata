'use strict';
const bridge=window.CielataProviders;
const torrents=window.CielataTorrents;
let pendingTorrent;
function torrentHash(raw){
  if(typeof raw!=='string')return '';
  let value=raw.trim();
  if(/^magnet:\?/i.test(value)){
    const xt=new URLSearchParams(value.slice(8)).getAll('xt').find(x=>/^urn:btih:/i.test(x));
    value=xt?.slice(9)||'';
  }
  if(/^[a-f0-9]{40}$/i.test(value))return value.toLowerCase();
  if(!/^[a-z2-7]{32}$/i.test(value))return '';
  let buf=0,bits=0,hex='';
  for(const c of value.toUpperCase()){
    buf=(buf<<5)|'ABCDEFGHIJKLMNOPQRSTUVWXYZ234567'.indexOf(c);bits+=5;
    if(bits>=8){bits-=8;hex+=((buf>>>bits)&255).toString(16).padStart(2,'0')}
  }
  return hex;
}
function episodeTag(name){
  const match=name.match(/(?:^|[^a-z0-9])(?:s(\d{1,3})[ ._-]*e(\d{1,4})|(\d{1,3})x(\d{1,4}))(?!\d)/i);
  if(!match)return null;
  return {season:Number(match[1]||match[3]),episode:Number(match[2]||match[4])};
}
function torrentItem(hash,file){
  return {type:'local',name:file.name,id:'torrent:'+hash+':'+file.index};
}
function resumeTorrent(m){
  const match=/^torrent:([0-9a-f]{40}):(\d+)$/.exec(m.id);
  if(!match)return false;
  beginTorrent(main,match[1],'',null,null,Number(match[2]));
  return true;
}
function torrentPicker(parent,pack,choose,active=null){
  const rows=pack.files.map(file=>({...file,tag:episodeTag(file.name)}));
  const seasons=[...new Set(rows.map(f=>f.tag?.season??-1))].sort((a,b)=>(a>0?a:10000-a)-(b>0?b:10000-b));
  const tabs=el('div','','tabs'),list=el('div','','packList');
  function show(season){
    for(const [i,b] of Array.from(tabs.children).entries())b.setAttribute('aria-pressed',String(seasons[i]===season));
    list.replaceChildren();
    const files=rows.filter(f=>(f.tag?.season??-1)===season).sort((a,b)=>
      (a.tag?.episode||0)-(b.tag?.episode||0)||a.name.localeCompare(b.name,undefined,{numeric:true}));
    for(const f of files){
      const b=btn('',()=>choose(f),'packFile');
      const h=historyMap[torrentItem(pack.hash,f).id];
      const labels=[f.tag?'Episode '+f.tag.episode:'File '+(f.index+1)];
      if(f.size)labels.push(f.size>=1073741824?(f.size/1073741824).toFixed(2)+' GB':Math.ceil(f.size/1048576)+' MB');
      if(f.index===active){labels.push('Now playing');b.setAttribute('aria-current','true');b.disabled=true}
      else if(h?.done)labels.push('Watched');
      else if(h?.at)labels.push('Resume '+clock(h.at));
      b.append(el('small',labels.join(' · ')),el('strong',f.name));
      list.append(b);
    }
    list.scrollTop=0;
    const current=list.querySelector('[aria-current]');
    if(current)list.scrollTop=current.offsetTop-list.offsetTop;
  }
  for(const s of seasons)tabs.append(btn(s===-1?'Files':s===0?'Specials':'Season '+s,()=>show(s)));
  if(seasons.length>1||seasons[0]!==-1)parent.append(tabs);
  parent.append(list);
  const start=rows.find(f=>f.index===active);
  show(start?start.tag?.season??-1:seasons[0]);
  const selected=tabs.querySelector('[aria-pressed=true]');
  if(selected)tabs.scrollLeft=selected.offsetLeft-tabs.offsetLeft;
}
function cancelTorrent(){
  if(!pendingTorrent)return;
  const {id,panel}=pendingTorrent;pendingTorrent=null;
  torrents.stop(id);panel.remove();
}
function beginTorrent(parent,hash,encoded='',m=null,v=null,index=null,sourceKey=null){
  if(!parent.isConnected||!torrents||choosing||viewer.kid)return;
  if(!hash&&!encoded)return inform('Enter a public BitTorrent v1 magnet or info hash.');
  if(playing?.torrent)return inform('Stop the current torrent before opening another.');
  cancelTorrent();
  const id=Array.from(crypto.getRandomValues(new Uint8Array(16)),x=>x.toString(16).padStart(2,'0')).join('');
  const panel=el('section','','panel torrentPanel'),note=el('p','Waiting for permission…'),files=el('div','','torrentFiles');
  note.setAttribute('aria-live','polite');
  panel.append(el('h2','Torrent playback'),note,files,btn('Cancel',cancelTorrent));
  parent.prepend(panel);
  panel.scrollIntoView({block:'nearest'});
  pendingTorrent={id,panel,note,files,m,v,index,sourceKey,profile:viewer.id,hash};
  torrents.begin(id,hash,encoded);
}
window.torrentResult=(id,event,data)=>{
  if(event==='stats'){playing?.peerStats?.(id,data);return}
  const p=pendingTorrent;
  if(!p||p.id!==id)return;
  if(choosing||viewer.kid||p.profile!==viewer.id||!p.panel.isConnected)return cancelTorrent();
  if(event==='error'){cancelTorrent();inform(data);return}
  if(event==='hash'){p.hash=torrentHash(data);return}
  if(event==='status'){p.note.textContent=data;return}
  if(event==='files'){
    const filesBox=p.files;
    const files=p.files=JSON.parse(data);
    const select=f=>{
      p.selected=f;
      filesBox.replaceChildren();p.note.textContent='Preparing '+f.name;
      torrents.select(id,f.index);
    };
    const match=files.find(f=>f.index===p.index);
    if(match||files.length===1&&p.index==null)return select(match||files[0]);
    p.note.textContent='Choose a video to play';
    torrentPicker(filesBox,p,select);
  }
  if(event==='ready'){
    pendingTorrent=null;p.panel.remove();
    const m=p.m||torrentItem(p.hash,p.selected);
    playFile(null,m,p.v,'swarm/'+id,{hash:p.hash,files:p.files,selected:p.selected},p.sourceKey);
  }
};
function torrentLibrary(){
  if(!torrents||viewer.kid)return;
  const panel=el('section','','panel'),form=el('form'),input=el('input');
  input.placeholder='Magnet link or info hash';input.setAttribute('aria-label',input.placeholder);
  input.autocomplete='off';input.spellcheck=false;input.maxLength=16384;
  form.append(input,el('button','Open','primary'));
  form.onsubmit=e=>{e.preventDefault();beginTorrent(panel,torrentHash(input.value))};
  panel.append(el('h2','Torrent playback'),el('p','Public v1 torrents only. Uses peer discovery without embedded trackers or web seeds. Peers can see your IP address. Uploads and downloads use data.'),form,
    btn('Open .torrent file',()=>chooseFile('.torrent,application/x-bittorrent',file=>{
      if(!file.size||file.size>2097152)return inform('Choose a torrent file up to 2 MB.');
      const reader=new FileReader();
      reader.onload=()=>beginTorrent(panel,'',String(reader.result).split(',')[1]);
      reader.onerror=()=>inform('Could not read torrent file.');
      reader.readAsDataURL(file);
    })));
  main.append(panel);
}
const requests=new Map();
let sequence=0;
window.providerResult=(id,token)=>{
  requests.get(id)?.(token);requests.delete(id);
};
function authorize(raw,media=false){
  return new Promise((resolve,reject)=>{
    const id=++sequence;
    requests.set(id,token=>token?resolve(token):reject(Error('Host not approved')));
    bridge.authorize(id,raw,media);
  });
}
async function providerData(url){
  const token=await authorize(url);
  try{
    const response=await fetch('/approved/'+token,{credentials:'omit',cache:'no-store'});
    if(!response.ok)throw Error();
    return await response.json();
  }finally{bridge.release(token)}
}
function addonSettings(){
  if(!bridge)return;
  const panel=el('section','','panel');
  panel.append(el('h2','Stream and subtitle add-ons'),el('p','Install a trusted HTTPS manifest. Links are encrypted on this device. Supports direct video, public torrent hashes, SRT and VTT.'));
  const providers=read('providers',[]);
  for(const p of providers){
    const item=el('div','','row');
    item.append(el('strong',p.name),el('small',p.host));
    const disable=btn(p.enabled?'Disable':'Enable',()=>{
      p.enabled=!p.enabled;write('providers',providers);stopVideo();bridge.reset();render(scrollY);
    });
    disable.setAttribute('aria-pressed',String(p.enabled));
    item.append(disable,btn('Remove',()=>{
      write('providers',providers.filter(v=>v.host!==p.host));stopVideo();bridge.reset();render(scrollY);
    }));
    panel.append(item);
  }
  const input=el('input'),form=el('form'),submit=el('button','Install','primary'),error=el('p');
  input.type='password';input.autocomplete='off';input.placeholder='https://…/manifest.json';
  input.setAttribute('aria-label','Add-on manifest URL');input.required=true;
  form.append(input,submit);
  form.onsubmit=async e=>{
    e.preventDefault();submit.disabled=true;error.textContent='';
    try{
      const url=new URL(input.value.trim().replace(/^stremio:\/\//,'https://'));
      if(url.protocol!=='https:'||url.port||url.username||url.password||url.search||url.hash||!url.pathname.endsWith('/manifest.json'))throw Error();
      if(providers.some(p=>p.host===url.host)){error.textContent='Remove this provider before replacing its configuration.';return}
      const manifest=await providerData(url.href);
      if(!form.isConnected)return;
      const resources=manifest.resources.map(r=>r.name||r).filter(r=>['stream','subtitles'].includes(r));
      if(!resources.length){error.textContent='No compatible streams or subtitles.';return}
      const sealed=bridge.seal(viewer.id,url.href);
      if(!sealed)throw Error();
      providers.push({host:url.host,name:String(manifest.name||url.host).slice(0,60),sealed,resources,enabled:true});
      if(write('providers',providers))render(scrollY);
    }catch{error.textContent='Could not install. Check the manifest, provider approval and connection.'}
    finally{submit.disabled=false}
  };
  panel.append(form,error);
  if(providers.length)panel.append(btn('Revoke session approvals',()=>{stopVideo();bridge.reset();inform('Approvals cleared')}));
  main.append(panel);
}
let transfer=null;
window.videoProgress=(id,percent)=>{
  if(transfer?.id!==id)return;
  transfer.percent=percent;
  const bar=document.getElementById('transfer');
  if(bar)bar.textContent='Downloading · '+percent+'% · Cancel';
};
async function downloadVideo(url,m,v){
  if(transfer)return inform('Another video is downloading');
  const profile=viewer.id;
  try{
    const token=await authorize(url,true);
    if(profile!==viewer.id){bridge.release(token);return}
    const id=++sequence;
    if(!bridge.download(id,token))return inform('Download unavailable');
    transfer={id,percent:0};
    inform('Downloading · manage in Library');
    const name=await new Promise(resolve=>requests.set(id,resolve));
    transfer=null;
    if(name){
      const storageKey=profile==='default'?'downloads':profile+'.downloads';
      const items=JSON.parse(localStorage.getItem(storageKey)||'[]');
      const episode=v?{season:v.season,episode:v.episode,title:v.title||v.name}:null;
      items.unshift({name,m:compact(m),v:episode});
      try{localStorage.setItem(storageKey,JSON.stringify(items))}
      catch{bridge.removeVideo(name);throw Error()}
    }
    if(profile===viewer.id){
      inform(name?'Available offline':'Download cancelled or unavailable');
      if(tab==='Library'&&!detail)render(scrollY);
    }
  }catch{inform('Could not download this file')}
}
function downloads(){
  if(!bridge)return;
  if(transfer){
    const cancel=btn('Downloading · '+transfer.percent+'% · Cancel',()=>bridge.cancelDownload());
    cancel.id='transfer';main.append(cancel);
  }
  const files=read('downloads',[]);
  if(files.length)main.append(el('h2','Downloads'));
  for(const {m,v,name} of files){
    const row=el('div','','row');
    row.append(btn(m.name+(v?' · S'+v.season+' E'+v.episode:''),()=>playFile(null,m,v,'offline/'+name)),
      btn('Remove',()=>{
        const ask=el('div','','panel');
        ask.append(el('p','Remove this download from your device?'),btn('Cancel',()=>ask.remove()),btn('Remove file',()=>{
          if(playing?.id===identify(m,v))stopVideo();
          if(bridge.removeVideo(name)){write('downloads',files.filter(f=>f.name!==name));render(scrollY)}
          else inform('Cannot remove download');
        }));
        row.append(ask);
      }));
    if(viewer.pin&&approvedTitles().some(item=>item.id===m.id)){
      const item=files.find(x=>x.name===name);
      row.append(option('Share download with kids',item,'shared',()=>write('downloads',files)));
    }
    main.append(row);
  }
}
function subtitleSources(drawer,m,id,load){
  if(!bridge||m.type==='local')return;
  const list=read('providers',[]).filter(p=>p.enabled&&p.resources?.includes('subtitles'));
  if(!list.length)return;
  const rows=el('div','','sources');
  for(const p of list){
    const find=btn('Find on '+p.name,async()=>{
      find.disabled=true;
      try{
        const manifest=bridge.open(viewer.id,p.sealed);
        if(!manifest||new URL(manifest).host!==p.host)throw Error();
        const data=await providerData(new URL('subtitles/'+m.type+'/'+id+'.json',manifest).href);
        if(!find.isConnected)return;
        rows.replaceChildren();
        const subs=(data.subtitles||[]).filter(s=>typeof s.url==='string'&&s.url.startsWith('https://'));
        subs.sort((a,b)=>Number(b.lang===prefs.subLanguage)-Number(a.lang===prefs.subLanguage));
        for(const s of subs.slice(0,35)){
          let url;try{url=new URL(s.url)}catch{continue}
          const b=btn((s.lang||'Unknown')+' · '+url.host,async()=>{
            b.disabled=true;let token;
            try{
              token=await new Promise((resolve,reject)=>{
                const n=++sequence;
                requests.set(n,key=>key?resolve(key):reject(Error()));
                bridge.caption(n,s.url);
              });
              const result=await fetch('/approved/'+token,{cache:'no-store'});
              if(!result.ok)throw Error();
              const cues=parseSubtitles(await result.text());
              if(!cues.length)throw Error();
              if(!b.isConnected)return;
              prefs.subLanguage=s.lang;write('preferences',prefs);
              load(cues);
            }catch{inform('Cannot load these captions')}
            finally{if(token)bridge.release(token);b.disabled=false}
          });
          rows.append(b);
        }
        if(!rows.childElementCount)rows.append(el('p','No subtitles found.'));
      }catch{inform('Subtitle provider unavailable')}
      finally{find.disabled=false}
    });
    drawer.append(find);
  }
  drawer.append(rows);
}
const qualities=['All qualities','4K','1080p','720p','SD','Other'];
const transports=['All types','Torrent','Direct','External'];
const sourceDefaults={quality:0,source:0,query:'',peers:0,gb:0,hdr:false,codec:'',language:'',exclude:''};
function sourceQuality(text){
  for(const word of text.toLowerCase().split(/[^a-z0-9]+/)){
    if(['2160p','2160','4k','uhd','3840x2160'].includes(word))return 1;
    if(['1080p','1080i','1080','1920x1080','fhd'].includes(word))return 2;
    if(['720p','720','1280x720'].includes(word))return 3;
    if(['480p','360p','576p','sd'].includes(word))return 4;
  }
  return 5;
}
function sourcePeers(r){
  if(/^\d+$/.test(String(r.seeders)))return Number(r.seeders);
  for(const s of [r.description,r.title,r.name]){
    const n=String(s||'').match(/👤\s*(\d+)/);
    if(n)return Number(n[1]);
  }
  return null;
}
function sourceMetadata(r,provider,type){
  const summary=[r.name,r.title,r.description].join(' ').toLowerCase();
  const text=summary+' '+String(r.behaviorHints?.filename||'').toLowerCase();
  const bytes=r.behaviorHints?.videoSize,parsed=text.match(/💾\s*(\d+(?:\.\d+)?)\s*([mg])i?b/);
  const size=Number.isFinite(bytes)?bytes/1073741824:parsed?Number(parsed[1])/(parsed[2]==='m'?1024:1):null;
  return {provider,type,text,summary,size,peers:sourcePeers(r),quality:sourceQuality(text),
    hdr:/(?:^|[^a-z0-9])(?:hdr|(?:dv|dovi)(?:[^a-z0-9]|$))|dolby vision/.test(text),
    normalized:text.replace(/h\.?265|x265/g,'hevc').replace(/h\.264|x264/g,'h264')};
}
function sourceMatches(s,f,saver){
  if(saver&&sourceQuality(s.summary)<=2)return false;
  if(f.source&&f.source!==s.type)return false;
  if(f.quality&&s.type!==3&&f.quality!==s.quality)return false;
  if(f.peers>0&&s.type===1&&(s.peers??0)<f.peers)return false;
  if(f.gb>0&&(s.size===null||s.size>f.gb))return false;
  if(f.hdr&&!s.hdr)return false;
  const codec=f.codec.trim().toLowerCase().replace(/\./g,'').replace(/^[xh]265$/,'hevc').replace(/^x264$/,'h264');
  if(!s.normalized.includes(codec)||!s.text.includes(f.language.trim().toLowerCase()))return false;
  const provider=s.provider.toLowerCase();
  const contains=term=>s.text.includes(term)||provider.includes(term);
  if(f.exclude.toLowerCase().split(',').map(t=>t.trim()).some(t=>t&&contains(t)))return false;
  return f.query.toLowerCase().split(/\s+/).every(contains);
}
function sourceCandidate(r,name){
  if(!r||typeof r!=='object')return;
  const url=raw=>{
    if(typeof raw!=='string'||!raw.startsWith('https://'))return;
    try{
      const u=new URL(raw);
      if(!u.username&&!u.password&&!u.port&&!u.hash)return u;
    }catch{}
  };
  const direct=url(r.url),external=url(r.externalUrl);
  let type,href,hash;
  if(direct&&!r.behaviorHints?.proxyHeaders&&!/\.(m3u8|mpd|torrent)$/i.test(direct.pathname)){
    type=2;href=direct;
  }else if(torrents&&direct&&!r.behaviorHints?.proxyHeaders&&/\.torrent$/i.test(direct.pathname)){type=1;href=direct}
  else if(torrents&&(hash=torrentHash(r.infoHash||r.url||r.externalUrl)))type=1;
  else if(external&&bridge.external){type=3;href=external}
  else return;
  const index=Number.isInteger(r.fileIdx)?r.fileIdx:null;
  return {...sourceMetadata(r,name,type),hash,href,index,
    title:String(r.title||r.description||r.behaviorHints?.filename||r.name||transports[type]).slice(0,320),
    label:String(r.name||'').slice(0,90)};
}
async function sourceFingerprint(s){
  const value=s.hash?s.hash+':'+s.index:s.href.href;
  const digest=await crypto.subtle.digest('SHA-256',new TextEncoder().encode(value));
  return Array.from(new Uint8Array(digest).slice(0,16),n=>n.toString(16).padStart(2,'0')).join('');
}
function smartSource(items,last){
  const aliases=['en eng english','ja jpn japanese','es spa spanish','fr fra fre french','de deu ger german','ko kor korean','zh chi zho chinese','it ita italian','tl fil tgl tagalog filipino','pt por portuguese','hi hin hindi',
    'ar ara arabic','ru rus russian','id ind indonesian','th tha thai','vi vie vietnamese','nl nld dut dutch',
    'tr tur turkish','pl pol polish','sv swe swedish','ta tam tamil','te tel telugu','yue cantonese','cmn mandarin'];
  const tags=String(prefs.audio||'en').toLowerCase().split(/[-_]/)[0];
  const lang=(aliases.find(a=>a.split(' ').includes(tags))||tags).split(' ');
  let best,rank;
  for(const s of items){
    if(s.type===3)continue;
    const words=s.summary.split(/[^a-z0-9]+/),n=s.peers??0,q=sourceQuality(s.summary);
    const health=s.peers===null?1:n===0?0:2+Math.min(20,Math.floor(n/[1,8,3,2,1,1][q]));
    const score=[Number(!!last&&last===s.key&&!(prefs.reliable&&s.type===1&&s.peers===0)),Number(s.type===2),
      Number(s.peers!==0),lang.some(a=>words.includes(a))?2:words.some(w=>['en','eng','english'].includes(w))?1:0,
      prefs.reliable&&s.type===1?health:0,[0,40,35,20,5,0][q]+Math.min(n,50),n];
    const diff=rank?score.findIndex((x,i)=>x!==rank[i]):-1;
    if(!rank||diff>=0&&score[diff]>rank[diff]){best=s;rank=score}
  }
  return best;
}
function sourcePanel(list,m,v,providers){
  const id=identify(m,v);
  const f={...sourceDefaults,...read('sourceFilters',{})};
  const last=privateMode?null:read('lastSources',{})[id];
  const groups=[],fields=[],bar=el('section','','sourceFilters'),head=el('div','','row');
  const clear=btn('Clear filters',()=>{
    Object.assign(f,sourceDefaults);
    for(const [node,k] of fields)if(k==='hdr')node.checked=false;else node.value=String(f[k]);
    changed();
  });
  const count=el('strong','Sources');count.setAttribute('aria-live','polite');
  head.append(count,clear);
  const pair=el('div','','filterPair'),limits=el('div','','filterPair'),extra=el('div','','filterExtra');
  extra.hidden=true;
  const advanced=btn('Advanced filters',()=>{
    extra.hidden=!extra.hidden;advanced.setAttribute('aria-expanded',String(!extra.hidden));
  });
  advanced.setAttribute('aria-label','Advanced filters');
  advanced.setAttribute('aria-expanded','false');
  function input(k,hint,max){
    const box=el('input');
    box.setAttribute('aria-label',hint);box.placeholder=hint;box.value=f[k];box.autocomplete='off';
    if(max){box.type='number';box.min=0;box.max=max;box.step=k==='gb'?.1:1;box.inputMode=k==='gb'?'decimal':'numeric'}
    else box.maxLength=k==='query'?100:120;
    box.oninput=()=>{
      const n=Math.max(0,Math.min(max,Number(box.value)||0));
      f[k]=max?(k==='peers'?Math.floor(n):n):box.value;changed();
    };
    if(max)box.onblur=()=>{box.value=f[k]};
    fields.push([box,k]);return box;
  }
  for(const [k,options] of [['quality',qualities],['source',transports]]){
    const select=el('select');select.setAttribute('aria-label',k==='quality'?'Quality':'Source type');
    options.forEach((t,i)=>select.add(new Option(t,String(i))));
    select.value=String(f[k]);select.onchange=()=>{f[k]=Number(select.value);changed()};
    fields.push([select,k]);pair.append(select);
  }
  for(const [k,title,max] of [['peers','Minimum seeders',100000],['gb','Maximum GB',5000]]){
    const label=el('label',title);label.append(input(k,title,max));limits.append(label);
  }
  const hdr=option('HDR or Dolby Vision',f,'hdr',changed);
  fields.push([hdr.querySelector('input'),'hdr']);
  extra.append(limits,el('small','Zero removes a limit. Unknown values are excluded when limited.'),hdr,
    input('codec','Codec (HEVC, AV1…)'),input('language','Language keyword'),input('exclude','Exclude keywords, comma separated'));
  bar.append(head,input('query','Filter by provider, language, codec…'),pair,advanced,extra);
  if(prefs.saver)bar.append(el('small','Data saver hides 4K and 1080p. Change this in Settings.'));
  const smart=btn('',()=>{},'smartSource');
  smart.hidden=true;bar.append(smart);list.append(bar);
  function changed(){
    if(!privateMode)write('sourceFilters',f);
    draw();
  }
  async function play(s,b){
    if(s.type===3){if(!playing)bridge.external(s.href.href);else inform('Stop playback before opening another app.');return}
    if(s.type===1){
      let encoded='';
      if(!s.hash){
        b.disabled=true;
        let grant;
        try{
          grant=await authorize(s.href.href,true);
          if(!b.isConnected)return;
          const response=await fetch('/approved/'+grant,{credentials:'omit',cache:'no-store'});
          if(!response.ok)throw Error();
          const bytes=await response.blob();
          if(!bytes.size||bytes.size>2097152)throw Error();
          encoded=await new Promise((resolve,reject)=>{
            const reader=new FileReader();
            reader.onerror=reject;
            reader.onload=()=>resolve(String(reader.result).split(',')[1]);
            reader.readAsDataURL(bytes);
          });
          if(!b.isConnected||!sourceMatches(s,f,prefs.saver))return;
        }catch{inform('Torrent file unavailable or host not approved');return}
        finally{if(grant)bridge.release(grant);b.disabled=false}
      }
      if(list.closest('.drawer')||playing?.torrent){
        const ask=el('section','','panel switchSource');
        list.querySelector('.switchSource')?.remove();
        ask.append(el('h2','Switch torrent source?'),el('p','This stops playback and requests permission for a new torrent session.'),
          btn('Cancel',()=>ask.remove()),btn('Stop and switch',()=>{
            if(!ask.isConnected||!sourceMatches(s,f,prefs.saver))return;
            ask.remove();stopVideo();beginTorrent(main,s.hash||'',encoded,m,v,s.index,s.key);
          },'primary'));
        list.prepend(ask);ask.scrollIntoView({block:'nearest'});
      }else beginTorrent(list,s.hash||'',encoded,m,v,s.index,s.key);
      return;
    }
    b.disabled=true;
    try{
      const token=await authorize(s.href.href,true);
      if(!b.isConnected||!sourceMatches(s,f,prefs.saver)){bridge.release(token);return}
      playFile(null,m,v,token,null,s.key);
    }catch{inform('Playback host not approved')}
    finally{b.disabled=false}
  }
  function draw(){
    list.querySelector('.switchSource')?.remove();
    const changedKeys=Object.keys(sourceDefaults).filter(k=>f[k]!==sourceDefaults[k]);
    clear.disabled=!changedKeys.length;
    advanced.textContent=changedKeys.some(k=>!['source','quality','query'].includes(k))?'Advanced filters · On':'Advanced filters';
    const visible=[];
    let loaded=false;
    for(const g of groups){
      if(!g.items)continue;
      loaded=true;
      const matches=g.items.filter(s=>(!playing||s.type!==3)&&sourceMatches(s,f,prefs.saver));
      for(const s of matches)visible.push(s);
      g.rows.replaceChildren();
      if(!matches.length)g.rows.append(el('p',g.items.length?'No matching sources.':'No compatible sources found.'));
      let offset=0;
      function more(){
        const fragment=document.createDocumentFragment();
        for(const s of matches.slice(offset,offset+20)){
          const card=el('article','','streamCard'),b=btn('',()=>play(s,b));
          const meta=[transports[s.type],s.quality!==5&&qualities[s.quality],s.peers!==null&&s.peers+' seeders',
            s.size!==null&&s.size.toFixed(2)+' GB',s.href?.host].filter(Boolean);
          if(last&&last===s.key)b.append(el('small','Last used'));
          if(s.peers>=10&&s.peers===g.popular)b.append(el('small','Popular','popular'));
          b.append(el('small',meta.join(' · ')),el('strong',s.title));
          if(s.label&&s.label!==s.title)b.append(el('span',s.label));
          if(s.type===3)b.append(el('span','Open provider ↗'));
          card.append(b);
          if(s.type===2&&bridge.download&&!privateMode)card.append(btn('Download',()=>downloadVideo(s.href.href,m,v),'downloadSource'));
          fragment.append(card);
        }
        offset+=20;
        if(offset<matches.length){
          const next=btn('Show more · '+(matches.length-offset)+' remaining',()=>{next.remove();more()});
          fragment.append(next);
        }
        g.rows.append(fragment);
      }
      more();
    }
    count.textContent=loaded?'Sources · '+visible.length:'Sources';
    const best=smartSource(visible,last);
    smart.hidden=!best;
    if(best){
      smart.textContent=['Smart Play',best.provider,transports[best.type],best.quality!==5&&qualities[best.quality]].filter(Boolean).join(' · ');
      smart.onclick=()=>play(best,smart);
    }
  }
  for(const provider of providers){
    const rows=el('div'),g={rows};groups.push(g);
    const load=btn(provider.name,async()=>{
      load.disabled=true;g.items=null;draw();rows.replaceChildren(el('div','','loading'));
      try{
        const manifest=bridge.open(viewer.id,provider.sealed);
        if(!manifest||new URL(manifest).host!==provider.host)throw Error();
        const url=new URL('stream/'+m.type+'/'+id+'.json',manifest);
        const data=await providerData(url.href);
        if(!load.isConnected)return;
        const streams=Array.isArray(data.streams)?data.streams:[];
        g.popular=streams.reduce((n,r)=>Math.max(n,r?sourcePeers(r)||0:0),0);
        const items=streams.map(r=>sourceCandidate(r,provider.name)).filter(Boolean);
        for(let i=0;i<items.length;i+=40){
          if(!load.isConnected)return;
          await Promise.all(items.slice(i,i+40).map(async s=>{if(s.type!==3)s.key=await sourceFingerprint(s)}));
        }
        if(!load.isConnected)return;
        g.items=items;draw();
      }catch{rows.replaceChildren(el('p','Provider unavailable or permission denied.'))}
      finally{load.disabled=false}
    });
    list.append(load,rows);
  }
  draw();
}
function enabledStreams(){
  return read('providers',[]).filter(p=>p.enabled&&(!p.resources||p.resources.includes('stream')));
}
function addSources(actions,m,v){
  if(!bridge)return;
  const list=el('section','','sourceList');
  const toggle=btn('Sources',()=>{
    if(list.childElementCount){if(list.contains(pendingTorrent?.panel||null))cancelTorrent();list.replaceChildren();return}
    const providers=enabledStreams();
    if(!providers.length){
      list.append(btn('Set up stream add-ons',()=>{detail=null;tab='Settings';render();main.lastElementChild.scrollIntoView()}));return;
    }
    sourcePanel(list,m,v,providers);
  });
  actions.classList.add('sourceActions');
  actions.prepend(toggle);actions.append(list);
}