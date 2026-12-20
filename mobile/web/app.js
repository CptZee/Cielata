'use strict';
const main = document.querySelector('main'), nav = document.querySelector('nav');
const statusBox = document.querySelector('[role=status]');
let tab='Home', detail=null, query='', previousY=0, request, notice;
let enabled=localStorage.getItem('catalog')==='on';
let saved=JSON.parse(localStorage.getItem('library')||'[]');
const cache=new Map();
function el(tag,text='',cls=''){
  const node=document.createElement(tag);
  if(text) node.textContent=text;
  node.className=cls;
  return node;
}
function btn(text,click,cls=''){
  const node=el('button',text,cls);
  node.type='button'; node.onclick=click;
  return node;
}
function inform(text){
  clearTimeout(notice);statusBox.textContent=text;
  notice=setTimeout(()=>statusBox.textContent='',2200);
}
function art(url){
  const box=el('span','','art');box.setAttribute('aria-hidden','true');
  if(!url || !url.startsWith('https://')){box.textContent='?';return box}
  if(prefs.saver&&url.includes('/background/'))url=url.replace('/background/medium/','/poster/small/');
  const img=el('img');img.alt='';img.loading='lazy';
  img.onerror=()=>box.textContent='?';
  img.src=url;box.append(img);return box;
}
const paths={
  Home:'M3 10L12 3L21 10V21H15V14H9V21H3Z',
  Search:'M17 10A7 7 0 1 1 3 10A7 7 0 1 1 17 10M15 15L22 22',
  Library:'M5 3H19V21L12 16L5 21Z',
  Party:'M10 8a3 3 0 1 1 -6 0a3 3 0 1 1 6 0M1 20v-2a6 5 0 0 1 12 0v2M20 8a3 3 0 1 1 -6 0a3 3 0 1 1 6 0M14 13q9 0 9 7',
  Settings:'M3 6H8M12 6H21M3 18H12M16 18H21M8 3V9H12V3ZM12 15V21H16V15Z'
};
for(const [name,d] of Object.entries(paths)){
  if(name==='Party'&&!account)continue;
  const b=btn(name,()=>{detail=null;tab=name;render()});
  const ns='http://www.w3.org/2000/svg',svg=document.createElementNS(ns,'svg');
  svg.setAttribute('viewBox','0 0 24 24');svg.setAttribute('aria-hidden','true');
  const line=document.createElementNS(ns,'path');
  line.setAttribute('d',d);line.setAttribute('fill','none');line.setAttribute('stroke','currentColor');line.setAttribute('stroke-width','1.8');
  svg.append(line);b.prepend(svg);nav.append(b);
}
function summary(m){
  return [m.type==='series'?'Series':'Movie',m.releaseInfo||m.year,m.runtime].filter(Boolean).join('  ·  ');
}
function openTitle(m){
  if(choosing||(viewer.kid&&!approvedTitles().some(t=>t.id===m.id)))return;
  if(m.type==='local'){if(!resumeTorrent(m))pickVideo(m);return}
  previousY=scrollY;detail=m;render();
}
window.goBack=()=>{
  if(pendingTorrent){cancelTorrent();return true}
  if(playerBack()){render(scrollY);return true}
  if(main.querySelector('.pinForm')){render();return true}
  if(choosing)return false;
  if(detail){detail=null;render(previousY)}
  else if(tab!=='Home'){tab='Home';render()}
  else return false;
  return true;
};
function cards(label,items,grid=false,parent=main){
  if(!items.length)return;
  const group=el('div','',grid?'grid':'rail');
  for(const m of items){
    const b=btn('',()=>openTitle(m),'tile');
    b.append(art(m.poster),el('span',m.name));group.append(b);
  }
  if(label)parent.append(el('h2',label));
  parent.append(group);
}
function consent(){
  const panel=el('section','','panel');
  panel.append(el('small','CINEMETA'),el('h2','Browse movies and series'),
    el('p','When enabled, Cinemeta receives your searches and title requests. Artwork loads from external image providers. Your saved list stays on this device.'),
    btn(enabled?'Disable Cinemeta':'Enable Cinemeta',()=>{
      enabled=!enabled;localStorage.setItem(key('catalog'),enabled?'on':'off');
      cache.clear();query='';render();
    },'primary'));
  main.append(panel);
}
async function get(path,signal){
  if(!enabled)throw Error();
  if(cache.has(path))return cache.get(path);
  const res=await fetch('https://v3-cinemeta.strem.io/'+path+'.json',{signal,credentials:'omit'});
  if(!res.ok)throw Error();
  const data=await res.json();
  if(signal.aborted)throw Error();
  if(cache.size>=10)cache.delete(cache.keys().next().value);
  cache.set(path,data);return data;
}
function episodes(m,videos){
  const list=videos.filter(v=>Number.isInteger(v.season)&&Number.isInteger(v.episode));
  const seasons=[...new Set(list.map(v=>v.season))].sort((a,b)=>(a||999)-(b||999));
  if(!seasons.length)return;
  const tabs=el('div','','tabs'), content=el('div','','episodes');
  function choose(s){
    Array.from(tabs.children).forEach((b,i)=>b.setAttribute('aria-pressed',String(seasons[i]===s)));
    content.replaceChildren();
    const season=list.filter(v=>v.season===s).sort((a,b)=>a.episode-b.episode);
    const count=season.filter(v=>historyMap[identify(m,v)]?.done).length;
    const state=el('div','','row');
    const all=btn('Mark season watched',()=>{
      for(const v of season)historyMap[identify(m,v)]={m:compact(m),season:s,episode:v.episode,at:0,length:0,done:true,time:Date.now()};
      write('history',historyMap);choose(s);
    });
    all.disabled=privateMode||count===season.length;
    state.append(el('small',count+' of '+season.length+' watched'),all);
    content.append(state);
    const next=season.find(v=>!historyMap[identify(m,v)]?.done);
    if(next)state.append(btn('Next unwatched',()=>content.querySelector('.episode:not(.watched)')?.scrollIntoView({block:'center'}),'primary'));
    for(const v of season){
      const row=el('article','','episode');
      row.append(art(v.thumbnail),el('strong',v.episode+'. '+(v.title||v.name||'Episode')),el('p',v.overview||v.description||''));
      const actions=el('div','','row');
      actions.append(playButton(m,v),toggleWatch(m,v,()=>choose(s)));
      addSources(actions,m,v);hostButton(actions,m,v);
      row.classList.toggle('watched',!!historyMap[identify(m,v)]?.done);
      row.append(actions);content.append(row);
    }
  }
  for(const s of seasons)tabs.append(btn(s?'Season '+s:'Specials',()=>choose(s)));
  main.append(el('h2','Episodes'),tabs,content);const last=latest(m)?.season;
  choose(seasons.includes(last)?last:seasons[0]);
}
function showTitle(m){
  const row=el('div','','row'), toggle=btn('',()=>{
    const next=has()?saved.filter(v=>v.id!==m.id):[compact(m),...saved];
    try{localStorage.setItem(key('library'),JSON.stringify(next))}
    catch{inform('Unable to save on this device');return}
    saved=next;update();refreshRating();inform(has()?'Saved to library':'Removed from library');
  },'primary');
  function has(){return saved.some(v=>v.id===m.id)}
  function update(){toggle.textContent=has()?'Remove from library':'+ Save';}
  update();row.append(btn('‹ Back',window.goBack),toggle);
  const hero=el('section','','hero');
  hero.append(art(enabled?(m.background||m.poster):''),el('small',summary(m)+(m.imdbRating?'  ·  IMDb '+m.imdbRating:'')),el('h1',m.name));
  main.append(row,hero,el('h2','Overview'),el('p',m.description||'No synopsis available.'));
  if(m.type==='movie'){
    const actions=el('div','','row');
    actions.append(playButton(m),toggleWatch(m,null,()=>render(scrollY)));addSources(actions,m);hostButton(actions,m);main.append(actions);
  }
  const refreshRating=ratingControls(m);
  if(enabled && m.type==='series')episodes(m,m.videos||[]);
  approvalControl(m);
  discussion(m);
  if(!enabled && m.type==='series')for(const item of Object.values(historyMap).filter(x=>x.m.id===m.id&&x.episode)){
    main.append(btn('Play S'+item.season+' · E'+item.episode,()=>pickVideo(m,item)));
  }
}
async function render(y=0){
  cancelTorrent();
  request?.abort();request=new AbortController();
  const current=request,signal=current.signal;
  const timeout=setTimeout(()=>current.abort(),15000);
  main.replaceChildren();window.scrollTo(0,0);main.focus({preventScroll:true});
  for(const b of nav.children){
    if(b.textContent===tab)b.setAttribute('aria-current','page');else b.removeAttribute('aria-current');
  }
  const loading=el('div','','loading');loading.setAttribute('aria-label','Loading');
  try{
    nav.hidden=choosing||!!viewer.kid;
    const more=document.querySelector('header .more');
    if(more)more.hidden=nav.hidden;
    if(choosing){picker();return}
    if(viewer.kid){kidsPage();return}
    if(detail){
      const m=detail;
      if(!enabled){showTitle(m);return}
      main.append(btn('‹ Back',window.goBack),loading);
      const data=await get('meta/'+m.type+'/'+encodeURIComponent(m.id),signal);
      if(current!==request)return;
      if(!data.meta)throw Error();
      main.replaceChildren();showTitle(data.meta);return;
    }
    if(tab==='Legal'){legalPage();return}
    if(tab==='Explore'){menu();return}
    if(tab==='News'){newsPage(main);return}
    if(tab==='Community'){communityPage();return}
    if(tab==='Forum'){forumPage();return}
    if(tab==='Party'){partyPage();return}
    if(tab==='Settings'){main.append(el('h1','Settings'));settings();return}
    if(tab==='Library'){
      libraryPage();return;
    }
    if(!enabled){continueWatching();consent();main.append(btn('Open video from device',()=>pickVideo()));return}
    if(tab==='Search'){
      const form=el('form'),input=el('input'),submit=el('button','Search','primary');
      input.type='search';input.placeholder='Movies and series';input.maxLength=200;
      input.setAttribute('aria-label','Search movies and series');input.value=query;
      form.onsubmit=e=>{e.preventDefault();query=input.value.trim();render()};
      form.append(input,submit);main.append(form);searchHistory();
      if(!query)return;
    }
    main.append(loading);
    const searching=tab==='Search';
    const results=await Promise.allSettled(['movie','series'].map(async kind=>{
      const path='catalog/'+kind+'/top'+(searching?'/search='+encodeURIComponent(query):'');
      const data=await get(path,signal);
      return data.metas.filter(m=>/^tt\d+$/.test(m.id)&&m.name&&m.type===kind).slice(0,prefs.saver?8:24);
    }));
    if(current!==request)return;
    loading.remove();
    const [movies,series]=results.map(r=>r.value||[]);
    const first=movies[0]||series[0];
    if(!searching&&first&&mode==='All'){
      const featured=btn('',()=>openTitle(first),'hero');
      featured.append(art(first.background||first.poster),el('small','FEATURED  ·  '+summary(first)),el('strong',first.name),el('span','View details  ›','primary'));
      main.append(featured);
    }
    if(!searching&&mode==='All'){newsPage(main,true);continueWatching()}
    if(searching)filterResults(movies,series);else recommend(movies,series);
    if(results.some(r=>r.status==='rejected'))throw Error();
    if(!first)main.append(el('p','No titles found.'));
  }catch{
    if(current!==request)return;
    loading.remove();
    if(detail){main.replaceChildren();showTitle(detail)}
    main.append(el('p','Couldn’t load the catalog. Check your connection.'),btn('Retry',()=>render()));
  }finally{
    clearTimeout(timeout);
    if(current===request&&y)requestAnimationFrame(()=>{if(current===request)window.scrollTo(0,y)});
  }
}
if(account){
  const more=btn('☰',()=>go('Explore'),'more');more.setAttribute('aria-label','Explore');
  document.querySelector('header').append(more);
}
const avatar=btn('',switchProfiles);avatar.id='viewer';avatar.setAttribute('aria-label','Switch profile');document.querySelector('header').append(avatar);
applyPrefs();render();