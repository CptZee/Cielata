'use strict';
let feed=null;
function go(page){detail=null;tab=page;render()}
async function newsPage(container,brief=false){
  if(!account||!prefs.news)return;
  const root=el('section','','news');container.append(root);
  const row=el('div','','row');row.append(el('h2','Latest news'));
  if(brief)row.append(btn('All news',()=>go('News')));
  root.append(row,el('div','','loading'));
  if(!feed)feed=Promise.allSettled([true,false].flatMap(variety=>[true,false].map(async tv=>{
    const {xml}=await service('news',{variety,tv});
    const doc=new DOMParser().parseFromString(xml,'application/xml');
    return [...doc.querySelectorAll('item')].slice(0,10).map(item=>{
      const get=tag=>item.querySelector(tag)?.textContent.trim()||'';
      return {name:get('title'),url:get('link'),source:variety?'Variety':'Deadline',kind:tv?'Series':'Movies',time:Date.parse(get('pubDate'))};
    }).filter(v=>v.name&&/^https:\/\/(www\.)?(variety|deadline)\.com\//.test(v.url));
  })));
  const result=await feed;
  if(!root.isConnected)return;
  root.lastChild.remove();
  const items=result.flatMap(r=>r.value||[]).sort((a,b)=>b.time-a.time);
  if(!items.length){root.append(btn('Retry news',()=>{feed=null;render(scrollY)}));return}
  const list=el('div','',brief?'rail':'stories');
  for(const item of items.slice(0,brief?6:40)){
    const b=btn('',()=>account.article(item.url),'story');
    b.append(el('small',item.source+' · '+item.kind+' ↗'),el('strong',item.name));list.append(b);
  }
  root.append(list);
}
function communityPage(){
  main.append(el('h1','Community'));
  if(!authenticated||privateMode){
    main.append(el('p','Sign in and leave private mode to use community features.'),btn('Settings',()=>go('Settings')));return;
  }
  const output=el('div'),message=el('p');main.append(message,output);
  let handle='',discover=false;
  async function run(action='list',extra={}){
    if(!output.isConnected)return;
    message.textContent='';output.inert=true;
    try{
      const data=await service('community',{action,handle,discover,...extra});
      if(!output.isConnected)return;
      output.replaceChildren();
      if(!data.handle){
        const name=el('input'),form=el('form');name.placeholder='Public handle';name.maxLength=24;
        form.append(name,el('button','Register','primary'));
        form.onsubmit=e=>{e.preventDefault();run('register',{handle:name.value.trim()})};
        output.append(el('p','Choose 3–24 letters, numbers or underscores.'),form);return;
      }
      output.append(el('small','@'+data.handle));
      const tabs=segments(['My picks','Community picks','Forum'],discover?'Community picks':'My picks',choice=>{
        if(choice==='Forum'){go('Forum');return}
        discover=choice==='Community picks';handle='';run();
      });
      const search=el('form'),name=el('input');name.placeholder='Find a member';name.value=handle;
      search.append(name,el('button','View','primary'));
      search.onsubmit=e=>{e.preventDefault();handle=name.value.trim().toLowerCase().replace(/^@/,'');discover=false;run()};
      output.append(search,tabs);
      const friends=el('div','','tabs');
      for(const p of data.people)friends.append(btn('@'+p.handle+(p.activity?' · '+p.activity:''),()=>{handle=p.handle;discover=false;run()}));
      output.append(friends);
      if(handle&&handle!==data.handle){
        const following=data.people.find(p=>p.handle===handle)?.following;
        output.append(el('h2','@'+handle),btn(following?'Unfollow':'Follow',()=>run(following?'unfollow':'follow')));
        if(data.friend){
          const chat=el('section','','chat'),form=el('form'),input=el('input');
          for(const item of data.messages)chat.append(el('p',(item.mine?'You':handle)+' · '+item.body));
          input.placeholder='Message @'+handle;input.maxLength=600;
          form.append(input,el('button','Send','primary'));
          form.onsubmit=e=>{e.preventDefault();if(input.value.trim())run('send',{body:input.value.trim()})};
          output.append(chat,form);chat.scrollTop=chat.scrollHeight;
        }
      }else if(!discover&&saved.length){
        const panel=el('section','','panel'),input=el('input'),choices=el('div','','tabs'),opts={public:false};
        input.placeholder='Collection name';input.maxLength=60;
        panel.append(el('h2','Share a saved title'),input,option('Public to signed-in members',opts,'public',()=>{}),el('p','Tap a title to share. Private picks are visible to mutual followers.'),choices);
        for(const m of saved)choices.append(btn(m.name,()=>run('share',{media:m.id,kind:m.type,title:m.name,collection:input.value,public:opts.public})));
        output.append(panel);
      }
      for(const m of data.picks){
        const row=el('article','','panel'),vote=btn('Vote · '+m.votes,()=>run('vote',{handle:m.handle,media:m.id,voted:!m.voted}));
        vote.setAttribute('aria-pressed',String(m.voted));
        row.append(el('small','@'+m.handle+' · '+m.collection),btn(m.name,()=>openTitle(m)),vote);
        if(m.mine)row.append(btn('Unshare',()=>run('remove',{media:m.id})));
        output.append(row);
      }
      output.append(btn('Refresh',()=>run()));
    }catch(e){message.textContent=e.message}
    finally{output.inert=false}
  }
  run();
}
function forumPage(){
  main.append(el('h1','Title forums'),el('p','Choose a saved or recently watched title to open its discussion.'));
  const titles=new Map([...saved,...recent().map(h=>h.m)].filter(m=>m.type!=='local').map(m=>[m.id,m]));
  const search=el('input'),rows=el('div');
  search.placeholder='Search your titles';main.append(search,rows);
  function draw(){
    rows.replaceChildren();
    for(const m of titles.values()){
      if(!m.name.toLowerCase().includes(search.value.toLowerCase()))continue;
      rows.append(btn(m.name+'  ›',()=>{rows.replaceChildren(el('h2',m.name));discussion(m)},'date'));
    }
  }
  search.oninput=draw;draw();
}
function menu(){
  main.append(el('h1','Explore'));
  for(const name of ['News','Forum','Community','Settings']){
    const b=btn(name+'  ›',()=>{
      if(name==='News'&&!prefs.news){go('Settings');document.querySelector('#newsOpt')?.scrollIntoView();return}
      if(name==='Forum'&&(!authenticated||privateMode)){go('Community');return}
      go(name);
    },'date');
    main.append(b);
  }
}