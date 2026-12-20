'use strict';
let profiles=JSON.parse(localStorage.getItem('profiles')||'[{"id":"default","name":"Viewer","avatar":0}]');
let viewer=profiles[0], privateMode=false, choosing=profiles.length>1||!!profiles[0].pin;
const icons=['🌙','🪐','🦊','🐼','🌊','🎬','🌿','⚡'];
function key(name){return viewer.id==='default'?name:viewer.id+'.'+name}
function read(name,fallback){return JSON.parse(localStorage.getItem(key(name))||JSON.stringify(fallback))}
function write(name,data){
  try{localStorage.setItem(key(name),JSON.stringify(data));return true}
  catch{inform('Device storage is full');return false}
}
let historyMap=read('history',{}),prefs=read('preferences',{}),marks=read('marks',{});
function identify(m,v){return v?m.id+':'+v.season+':'+v.episode:m.id}
function compact(m){
  const {name,type,id,poster,background,description,releaseInfo,runtime}=m;
  return {name,type,id,poster,background,description,releaseInfo,runtime,genres:genresOf(m),imdbRating:m.imdbRating};
}
function remember(m,v,at,length,done=false){
  if(privateMode)return;
  const id=identify(m,v);
  historyMap[id]={m:compact(m),season:v?.season,episode:v?.episode,at,length,done,time:Date.now()};
  write('history',historyMap);
}
function toggleWatch(m,v,update){
  const id=identify(m,v);
  const b=btn(historyMap[id]?.done?'✓ Watched':'Mark watched',()=>{
    if(historyMap[id]?.done){delete historyMap[id];write('history',historyMap)}
    else remember(m,v,0,0,true);
    update();
  });
  b.disabled=privateMode;
  return b;
}
function latest(m){
  return Object.values(historyMap).filter(x=>x.m.id===m.id).sort((a,b)=>b.time-a.time)[0];
}
function recent(){
  const unique=new Map();
  for(const item of Object.values(historyMap).sort((a,b)=>b.time-a.time)){
    if(!unique.has(item.m.id))unique.set(item.m.id,item);
  }
  return [...unique.values()];
}
function continueWatching(){
  const rows=recent().filter(x=>!x.done&&x.at>0);
  if(!rows.length)return;
  main.append(el('h2','Continue watching'));
  const rail=el('div','','rail resume');
  for(const item of rows){
    const b=btn('',()=>openTitle(item.m),'resumeCard');
    const info=el('div'),bar=el('progress');
    bar.max=item.length;bar.value=item.at;
    info.append(el('strong',item.m.name),el('small',(item.episode?'S'+item.season+' · E'+item.episode+'   ':'')+clock(item.at)),bar);
    b.append(art(enabled?item.m.poster:''),info);rail.append(b);
  }
  main.append(rail);
}
function option(label,obj,field,callback){
  const row=el('label','','option'),input=el('input');
  input.type='checkbox';input.checked=!!obj[field];input.setAttribute('role','switch');
  input.onchange=()=>{obj[field]=input.checked;callback()};
  row.append(el('span',label),input);return row;
}
function applyPrefs(){
  document.body.classList.toggle('bigSubs',!!prefs.bigSubs);
  document.body.classList.toggle('larger',!!prefs.large);
  document.body.classList.toggle('contrast',!!prefs.contrast);
  document.body.classList.toggle('still',!!prefs.still);
  document.querySelector('#viewer').textContent=icons[viewer.avatar];
}
function selectViewer(p){
  stopVideo();bridge?.reset();viewer=p;privateMode=false;choosing=false;
  historyMap=read('history',{});prefs=read('preferences',{});marks=read('marks',{});
  enabled=localStorage.getItem(key('catalog'))==='on';saved=read('library',[]);
  query='';mode='All';filters={};tab='Home';detail=null;cache.clear();applyPrefs();render();
}
function picker(){
  main.append(el('h1','Who’s watching?'));
  const grid=el('div','','grid people');
  profiles.forEach(p=>{
    const b=btn('',()=>p.pin?pinPrompt(p,'Unlock'):selectViewer(p));
    b.append(el('strong',icons[p.avatar]),el('span',p.name));
    if(p.kid||p.pin)b.append(el('small',p.kid?'Kids':'PIN'));
    grid.append(b);
  });
  main.append(grid);
  if(profiles.length>=6||profiles.some(p=>p.pin||p.kid))return;
  newViewerForm(main);
}
function newViewerForm(container){
  let preset='Essentials';
  const form=el('form'),name=el('input'),create=el('button','Add','primary');
  name.placeholder='Profile name';name.maxLength=30;name.required=true;name.setAttribute('aria-label','Profile name');
  form.onsubmit=e=>{
    e.preventDefault();if(!name.value.trim())return;
    const p={id:String(Date.now()),name:name.value.trim(),avatar:profiles.length};
    if(familyActive()||profiles.length>=6||!commitProfiles([...profiles,p]))return;
    if(!choosing){signOut();feed=null}
    selectViewer(p);applyPreset(preset);render();
  };
  form.append(name,create);container.append(el('h2','New local profile'),form,presets(value=>{preset=value}));
}
function switchProfiles(){
  stopVideo();feed=null;signOut();bridge?.reset();detail=null;choosing=true;clearTimeout(notice);statusBox.textContent='';render();
}
function settings(){
  const panel=el('section','','panel'),faces=el('div','','faces');
  panel.append(el('h2',viewer.name),btn('Switch or add profile',switchProfiles));
  icons.forEach((icon,i)=>{
    const b=btn(icon,()=>{viewer.avatar=i;localStorage.setItem('profiles',JSON.stringify(profiles));applyPrefs();render()});
    b.setAttribute('aria-pressed',String(i===viewer.avatar));faces.append(b);
  });
  panel.append(faces,option('Private session',{privateMode},'privateMode',()=>{leaveRoom();stopVideo();privateMode=!privateMode;render()}),
    el('p','Private sessions pause history and recent searches. Catalog requests still reach the provider.'));
  main.append(panel);
  household();
  accountPanel();profileExtras();
  const options=el('section','','panel');
  options.append(el('h2','Playback and accessibility'));
  for(const [field,label] of Object.entries({saver:'Data saver',mini:'Keep playing while browsing',autoNext:'Autoplay next download',large:'Larger text',contrast:'High contrast',still:'Reduce motion',reliable:'Prioritize reliable torrents',retry:'Retry a failed stream once',autoSkip:'Auto-skip marked segments',eq:'Equalizer',dialogue:'Dialogue boost',stats:'Buffer statistics',bigSubs:'Larger subtitles'})){
    options.append(option(label,prefs,field,()=>{write('preferences',prefs);applyPrefs()}));
  }
  if(account){
    const opt=option('Load Variety and Deadline news',prefs,'news',()=>{feed=null;write('preferences',prefs)});
    opt.id='newsOpt';options.append(opt,el('p','These sites receive feed requests. Stories open in your browser.'));
  }
  window.analyticsSettings(options);
  personalization(options);main.append(options);consent();addonSettings();
}
function libraryPage(){
  main.append(el('h1','Your library'),btn('Open video from device',()=>pickVideo(),'primary'));
  torrentLibrary();downloads();continueWatching();
  const rows=recent();
  if(!saved.length)main.append(el('p','Save a movie or series to find it here.'));
  const visible=m=>enabled?m:{...m,poster:''};
  const priority=read('priority',{});
  for(const p of ['Up next','Normal','Later']){
    cards(p==='Normal'?'Saved':p,saved.filter(x=>(priority[x.id]||'Normal')===p).map(visible),true);
  }
  if(rows.length){
    const done=Object.values(historyMap).filter(x=>x.done);
    main.append(el('h2','Viewing insights'),el('p',done.length+' completed · '+rows.length+' titles'));
    cards('Watch history',rows.map(x=>visible(x.m)),true);
    main.append(btn('Clear watch history',()=>{
      const ask=el('section','','panel');
      ask.append(el('p','Clear progress and watched marks for '+viewer.name+'?'),
        btn('Cancel',()=>ask.remove()),btn('Clear history',()=>{stopVideo();historyMap={};write('history',{});localStorage.removeItem(key('lastSources'));render()},'primary'));
      main.append(ask);ask.scrollIntoView();
    }));
  }
}
function searchHistory(){
  if(privateMode)return;
  const queries=read('recent',[]);
  if(query){write('recent',[query,...queries.filter(q=>q!==query)].slice(0,8));return}
  if(!queries.length)return;
  const tabs=el('div','','tabs');
  for(const q of queries)tabs.append(btn(q,()=>{query=q;render()}));
  main.append(el('h2','Recent searches'),tabs,btn('Clear searches',()=>{write('recent',[]);render()}));
}
function presets(onSelect){
  const choices=['Data Saver','Privacy','Essentials','Full Features','Custom'];
  const group=el('div','','tabs');
  for(const name of choices){
    const b=btn(name,()=>{
      for(const item of group.children)item.setAttribute('aria-pressed',String(item===b));
      onSelect(name);
    });
    group.append(b);
  }
  return group;
}
function applyPreset(name){
  if(name==='Custom'){
    const custom=read('custom',null);
    if(!custom){inform('Save your current settings as Custom first');return}
    Object.assign(prefs,custom);
  }else{
    const full=name==='Full Features';
    Object.assign(prefs,{mini:full,retry:full,dialogue:full,autoSkip:full,saver:name==='Data Saver',still:name==='Data Saver'});
    if(name==='Privacy'){
      stopVideo();signOut();bridge?.reset();enabled=false;
      localStorage.setItem(key('catalog'),'off');
      for(const p of ['personal','news'])prefs[p]=false;
      write('providers',read('providers',[]).map(p=>({...p,enabled:false})));
      cache.clear();feed=null;query='';privateMode=true;
    }
  }
  write('preferences',prefs);applyPrefs();
}
function profileExtras(){
  const panel=el('section','','panel'),name=el('input'),form=el('form');
  name.value=viewer.name;name.maxLength=30;name.setAttribute('aria-label','Edit profile name');
  form.onsubmit=e=>{
    e.preventDefault();if(!name.value.trim())return;
    viewer.name=name.value.trim();localStorage.setItem('profiles',JSON.stringify(profiles));render(scrollY);
  };
  form.append(name,el('button','Rename'));
  panel.append(el('h2','Profile presets'),form,el('p','Presets change playback settings. Privacy signs out, disables providers, news and recommendations, and starts a private session. Data sharing stays opt-in.'));
  panel.append(presets(value=>{applyPreset(value);render(scrollY)}),btn('Save current as Custom',()=>{
    const values={};
    for(const field of ['mini','large','contrast','still','retry','autoSkip','eq','dialogue','stats','bigSubs','saver'])values[field]=!!prefs[field];
    if(write('custom',values))inform('Custom preset saved');
  }));
  main.append(panel);
  if(!account)return;
  const privacy=el('section','','panel'),ask=el('div');
  privacy.append(el('h2','Your data'),el('p','Saved titles, progress and app preferences are local to this profile. Exports include your viewing history. Keep the file private.'),
    btn('Export local data',()=>{
      const data={name:viewer.name,library:saved,history:historyMap,bookmarks:marks,preferences:prefs,ratings:read('ratings',{}),priority:read('priority',{}),recent:read('recent',[]),timings:read('timings',{})};
      window.CielataPlayer.exportData(JSON.stringify(data,null,2));
    }),
    btn('Clear profile data',()=>{
      ask.replaceChildren(el('p','Clear this profile’s saved titles, history, add-ons and settings? This cannot be undone. Your name, downloads, other profiles and cloud account will stay.'),
        btn('Cancel',()=>ask.replaceChildren()),btn('Clear local data',()=>{
          stopVideo();signOut();bridge?.reset();feed=null;
          for(const k of ['library','catalog','history','marks','preferences','custom','ratings','priority','recent','timings','providers','sourceFilters','lastSources'])localStorage.removeItem(key(k));
          selectViewer(viewer);
        },'primary'));
    }),ask,btn('Terms and privacy',()=>go('Legal')));
  main.append(privacy);
}
function legalPage(){
  main.append(el('h1','Terms and privacy'),el('p','Android preview. Profile controls are in Settings. Local clearing preserves downloads. For cloud account deletion, contact the address in the notice. Some desktop features described below are unavailable in this build.'));
  const copy=el('article','','legal');
  let ticket=0;
  async function show(name){
    const serial=++ticket;
    try{
      const response=await fetch('/'+name+'.txt');
      if(!response.ok)throw Error();
      const text=await response.text();
      if(ticket===serial)copy.textContent=text;
    }catch{copy.textContent='Unable to open document.'}
  }
  const docs={'Privacy':'PRIVACY','Terms':'TERMS','Community':'COMMUNITY',...(torrents?{'Torrent licenses':'TORRENT'}:{})};
  main.append(segments(Object.keys(docs),'Privacy',name=>show(docs[name])),copy);
  show('PRIVACY');
}

// Profile PINs gate the UI on a shared device. They do not encrypt the library.
const familyActive=()=>profiles.some(p=>p.kid);
const familyReady=()=>profiles.every(p=>p.kid||p.pin);
function commitProfiles(next){
  try{
    localStorage.setItem('profiles',JSON.stringify(next));
    profiles=next;
    viewer=profiles.find(p=>p.id===viewer.id)||profiles[0];
    return true;
  }catch{inform('Cannot save profiles. Free some storage and try again.');return false}
}
async function derivePin(value,salt){
  const material=await crypto.subtle.importKey('raw',new TextEncoder().encode(value),'PBKDF2',false,['deriveBits']);
  const bytes=await crypto.subtle.deriveBits({name:'PBKDF2',hash:'SHA-256',iterations:600000,salt:new Uint8Array(salt)},material,256);
  return btoa(String.fromCharCode(...new Uint8Array(bytes)));
}
function pinField(label){
  const input=el('input');
  input.type='password';input.inputMode='numeric';input.maxLength=8;input.pattern='[0-9]{4,8}';
  input.autocomplete='off';input.required=true;input.placeholder=label;input.setAttribute('aria-label',label);
  return input;
}
function pinPrompt(p,action){
  const unlock=action==='Unlock',remove=action==='Remove PIN';
  const panel=el('section','','panel'),form=el('form','','pinForm'),note=el('p');
  const old=pinField('Current PIN'),next=pinField('New PIN'),confirm=pinField('Confirm PIN');
  const submit=el('button',action,'primary');
  panel.append(el('h1',p.name),el('p',unlock?'Enter your profile PIN.':'Use 4–8 digits. Your profile PIN cannot be recovered.'),form,note);
  if(p.pin)form.append(old);
  if(!unlock&&!remove)form.append(next,confirm);
  form.append(submit,btn('Cancel',()=>render()));
  main.replaceChildren(panel);window.scrollTo(0,0);
  (p.pin?old:next).focus();
  const attempts='pinDelay.'+p.id;
  form.onsubmit=async event=>{
    event.preventDefault();
    if(submit.disabled)return;
    submit.disabled=true;
    try{
      const delay=JSON.parse(localStorage.getItem(attempts)||'{}');
      if(delay.until>Date.now()){
        note.textContent='Try again in '+Math.ceil((delay.until-Date.now())/1000)+' seconds.';return;
      }
      if(p.pin){
        const hash=await derivePin(old.value,p.pin.salt);
        if(!form.isConnected)return;
        if(hash!==p.pin.hash){
          const count=(delay.count||0)+1;
          const seconds=count<5?0:Math.min(300,30*2**(count-5));
          localStorage.setItem(attempts,JSON.stringify({count,until:Date.now()+seconds*1000}));
          note.textContent=seconds?'Too many attempts. Wait '+seconds+' seconds.':'Incorrect PIN.';
          old.value='';old.focus();return;
        }
        localStorage.removeItem(attempts);
      }
      if(unlock){selectViewer(p);return}
      if(remove&&familyActive())return;
      let pin=null;
      if(!remove){
        if(next.value!==confirm.value){note.textContent='The PINs do not match.';return}
        const salt=Array.from(crypto.getRandomValues(new Uint8Array(16)));
        pin={salt,hash:await derivePin(next.value,salt)};
      }
      if(!form.isConnected)return;
      if(commitProfiles(profiles.map(v=>v.id===p.id?{...v,pin}:v))){
        render();inform(remove?'PIN removed':'PIN saved');
      }
    }catch{note.textContent='PIN unavailable. Check storage and update Android System WebView.'}
    finally{submit.disabled=false}
  };
}
function household(){
  const panel=el('section','','panel');
  panel.append(el('h2','Household'),el('p','A PIN protects profile switching on this device. Local files remain accessible.'),
    btn(viewer.pin?'Change PIN':'Set PIN',()=>pinPrompt(viewer,viewer.pin?'Change PIN':'Set PIN')));
  if(viewer.pin&&!familyActive())panel.append(btn('Remove PIN',()=>pinPrompt(viewer,'Remove PIN')));
  if(!familyActive()&&profiles.length<6&&profiles.some(p=>p.pin))newViewerForm(panel);
  panel.append(el('h2','Kids profiles'));
  if(!familyReady())panel.append(el('p','Set a PIN for every adult before adding kids.'));
  else if(profiles.length<6){
    const form=el('form'),name=el('input');
    name.placeholder='Child’s name';name.required=true;name.maxLength=30;
    form.append(name,el('button','Add child','primary'));
    form.onsubmit=e=>{
      e.preventDefault();
      if(!name.value.trim()||!familyReady()||profiles.length>=6)return;
      const p={id:String(Date.now()),name:name.value.trim(),avatar:profiles.length,kid:true};
      if(commitProfiles([...profiles,p]))render(scrollY);
    };
    panel.append(el('p','Add adult viewers first. Kids share an approved list and can play only downloads you share. No online browsing or file picker.'),form);
  }
  for(const p of profiles.filter(x=>x.kid)){
    const row=el('div','','row');
    row.append(el('strong',icons[p.avatar]+' '+p.name),btn('Remove child',()=>{
      const ask=el('section','','confirm');
      ask.append(el('p','Remove '+p.name+' and their playback progress? Shared downloads stay on this device.'),
        btn('Cancel',()=>ask.remove()),btn('Remove profile',()=>{
          if(!commitProfiles(profiles.filter(x=>x.id!==p.id)))return;
          for(const suffix of ['history','marks','timings','preferences','library','ratings'])localStorage.removeItem(p.id+'.'+suffix);
          render(scrollY);
        },'primary'));
      row.replaceChildren(ask);
    }));
    panel.append(row);
  }
  const items=approvedTitles();
  if(items.length){
    panel.append(el('h2','Approved for kids'));
    for(const m of items){
      const row=el('div','','row');
      row.append(el('span',m.name),btn('Revoke',()=>{revokeTitle(m.id);render(scrollY)}));panel.append(row);
    }
  }
  main.append(panel);
}
function approvedTitles(){return JSON.parse(localStorage.getItem('kidsTitles')||'[]')}
function revokeTitle(id){
  for(const p of profiles.filter(p=>!p.kid)){
    const k=p.id==='default'?'downloads':p.id+'.downloads';
    const files=JSON.parse(localStorage.getItem(k)||'[]');
    if(files.some(x=>x.shared&&x.m.id===id)){
      for(const x of files)if(x.m.id===id)x.shared=false;
      localStorage.setItem(k,JSON.stringify(files));
    }
  }
  localStorage.setItem('kidsTitles',JSON.stringify(approvedTitles().filter(x=>x.id!==id)));
}
function approvalControl(m){
  if(!viewer.pin||viewer.kid||!/^tt\d+$/.test(m.id))return;
  const approved=approvedTitles().some(item=>item.id===m.id);
  const b=btn(approved?'Remove from Kids':'Approve for Kids',()=>{
    if(approved)revokeTitle(m.id);
    else localStorage.setItem('kidsTitles',JSON.stringify([...approvedTitles(),compact(m)]));
    render(scrollY);
  });
  main.append(b);
}
function sharedDownloads(m){
  if(!approvedTitles().some(t=>t.id===m.id))return [];
  return profiles.filter(p=>!p.kid).flatMap(p=>{
    const k=p.id==='default'?'downloads':p.id+'.downloads';
    return JSON.parse(localStorage.getItem(k)||'[]').filter(x=>x.shared&&x.m.id===m.id);
  });
}
function kidsPage(){
  const approved=approvedTitles();
  const m=approved.find(t=>t.id===detail?.id);
  if(!m){
    main.append(el('small','KIDS'),el('h1',viewer.name+'’s picks'));
    if(!approved.length)main.append(el('p','Ask an adult to approve titles on their movie or series page.'));
    for(const item of approved){
      const b=btn('',()=>openTitle(item),'date');
      b.append(el('strong',item.name),el('small',summary(item)));main.append(b);
    }
    return;
  }
  main.append(btn('‹ Back',window.goBack),el('h1',m.name),el('p',m.description||''));
  const files=sharedDownloads(m);
  if(!files.length)main.append(el('p','Ask an adult to share a download from Library.'));
  for(const {name,v} of files){
    const mark=historyMap[identify(m,v)];
    const label=v?'S'+v.season+' · E'+v.episode+'  '+(v.title||''):m.name;
    main.append(btn((mark?.done?'✓ ':mark?.at?'Resume '+clock(mark.at)+' · ':'Play · ')+label,()=>playFile(null,m,v,'offline/'+name),'date'));
  }
}