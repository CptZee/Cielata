'use strict';
let mode='All',filters={};
const genresOf=m=>Array.isArray(m.genres)?m.genres:typeof m.genre==='string'?m.genre.split(',').map(x=>x.trim()):[];
function segments(items,current,change){
  const row=el('div','','tabs');
  for(const item of items){
    const b=btn(item,()=>change(item));
    b.setAttribute('aria-pressed',String(current===item));row.append(b);
  }
  return row;
}
function ratingControls(m){
  const group=el('section','','titleOptions');
  const ratings=read('ratings',{}),priority=read('priority',{});
  function refresh(){
    group.replaceChildren();
    if(saved.some(x=>x.id===m.id)){
      group.append(el('small','WATCHLIST PRIORITY'),segments(['Up next','Normal','Later'],priority[m.id]||'Normal',p=>{
        priority[m.id]=p;write('priority',priority);refresh();
      }));
    }
    const row=el('div','','stars');row.append(el('span','My rating'));
    for(let i=1;i<=5;i++){
      const b=btn(i<=ratings[m.id]?'★':'☆',()=>{
        if(ratings[m.id]===i)delete ratings[m.id];else ratings[m.id]=i;
        write('ratings',ratings);refresh();
      });
      b.setAttribute('aria-label',i+' stars');b.setAttribute('aria-pressed',String(i<=ratings[m.id]));row.append(b);
    }
    group.append(row);
  }
  refresh();main.append(group);return refresh;
}
function recommend(movies,series){
  const all=movies.flatMap((m,i)=>[m,series[i]]).concat(series.slice(movies.length)).filter(Boolean);
  if(!all.length)return;
  const unseen=all.filter(m=>!latest(m));
  const tools=el('div','','discovery');
  tools.append(segments(['All','Movies','Series','Calendar'],mode,value=>{mode=value;render()}));
  main.append(tools);
  if(mode==='Calendar'){
    const dates=all.filter(m=>m.released&&Number.isFinite(Date.parse(m.released))).sort((a,b)=>Date.parse(b.released)-Date.parse(a.released));
    main.append(el('h2','Catalog release dates'),el('p','First release dates from the current catalog.'));
    for(const m of dates){
      const row=btn('',()=>openTitle(m),'date');
      row.append(el('small',String(m.released).slice(0,10)),el('strong',m.name));main.append(row);
    }
    if(!dates.length)main.append(el('p','No release dates available.'));
    return;
  }
  const filtered=all.filter(m=>mode==='All'||(mode==='Movies'?'movie':'series')===m.type);
  const mood=filters.mood||'All moods';
  const moods={'Light':['Comedy','Family'],'Thrilling':['Thriller','Action','Crime'],'Curious':['Documentary','History'],'Escapist':['Fantasy','Adventure','Sci-Fi']};
  const matches=m=>!moods[mood]||genresOf(m).some(g=>moods[mood].includes(g));
  const candidates=filtered.filter(matches);
  const pick=el('div','','tabs');
  const random=pool=>{
    if(pool.length)openTitle(pool[Math.floor(Math.random()*pool.length)]);
    else inform('No matching titles yet');
  };
  pick.append(btn('Unseen titles',()=>random(candidates.filter(m=>!latest(m)))),btn('My watchlist',()=>random(saved.filter(matches))));
  pick.hidden=true;
  tools.append(segments(['All moods',...Object.keys(moods)],mood,value=>{filters.mood=value;render(scrollY)}),
    btn('Surprise me',()=>pick.hidden=!pick.hidden,'shuffle'),pick);
  if(!candidates.length){main.append(el('p','No matches. Try another mood.'));return}
  if(prefs.personal&&!privateMode&&mode==='All'){
    const ratings=read('ratings',{}),weights=new Map();
    for(const m of [...saved,...recent().map(x=>x.m)]){
      for(const genre of genresOf(m))weights.set(genre,(weights.get(genre)||0)+(ratings[m.id]?ratings[m.id]-3:1));
    }
    const score=m=>genresOf(m).reduce((sum,g)=>sum+(weights.get(g)||0),0);
    const ranked=unseen.filter(matches).filter(m=>ratings[m.id]!==1).sort((a,b)=>score(b)-score(a));
    if(weights.size)cards('Recommended',ranked.slice(0,12));
    const last=recent().find(x=>x.done&&genresOf(x.m).length)?.m;
    if(last)cards('Because you watched '+last.name,ranked.filter(m=>genresOf(m).some(g=>genresOf(last).includes(g))).slice(0,8));
  }
  for(const type of ['movie','series']){
    const titles=candidates.filter(m=>m.type===type);
    cards(type==='movie'?'Movies':'Series',titles,mode!=='All');
  }
}
function filterResults(movies,series){
  const all=movies.concat(series);
  if(!all.length)return;
  const genres=[...new Set(all.flatMap(genresOf))].sort();
  const options=el('div'),results=el('div');
  let category='All genres',sort='Relevance';
  function draw(){
    options.replaceChildren(segments(['Relevance','Newest','Highest rated'],sort,v=>{sort=v;draw()}));
    if(genres.length)options.append(segments(['All genres',...genres],category,v=>{category=v;draw()}));
    results.replaceChildren();
    for(const type of ['movie','series']){
      const titles=all.filter(m=>m.type===type&&(category==='All genres'||genresOf(m).includes(category)));
      if(sort==='Newest')titles.sort((a,b)=>(parseInt(b.releaseInfo)||0)-(parseInt(a.releaseInfo)||0));
      if(sort==='Highest rated')titles.sort((a,b)=>(Number(b.imdbRating)||0)-(Number(a.imdbRating)||0));
      cards(type==='movie'?'Movies':'Series',titles,true,results);
    }
  }
  main.append(options,results);draw();
}
function personalization(panel){
  const ask=el('div','','confirm');
  const b=btn('',()=>{
    if(prefs.personal){prefs.personal=false;write('preferences',prefs);refresh();return}
    ask.replaceChildren(el('p','Use saved titles, ratings and viewing history on this device to suggest similar movies and series. This does not enable cloud sharing.'),
      btn('Cancel',()=>ask.replaceChildren()),btn('Agree and enable',()=>{prefs.personal=true;write('preferences',prefs);refresh()},'primary'));
  });
  function refresh(){
    ask.replaceChildren();b.textContent=prefs.personal?'Turn off recommendations':'Enable recommendations';
    b.setAttribute('aria-pressed',String(!!prefs.personal));
  }
  refresh();panel.append(el('h2','Personalized discovery'),b,ask);
}