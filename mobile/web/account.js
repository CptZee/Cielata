'use strict';
const account=window.CielataAccount;
let authenticated=false,serial=0;
const calls=new Map();
window.serviceReply=(id,status,text)=>{
  const callback=calls.get(id);
  if(!callback)return;
  calls.delete(id);callback(status,text);
};
function service(path,data){
  return new Promise((resolve,reject)=>{
    const id=++serial;
    calls.set(id,(code,text)=>{
      if(code===200){
        try{resolve(JSON.parse(text))}catch{reject(Error('Invalid response'))}
        return;
      }
      if(code===401)authenticated=false;
      reject(Error(({0:'',401:'Sign in again or check your credentials.',409:'Conflicting change. Refresh before trying again.',429:'Please wait a moment and try again.',400:'Check the details you entered.'})[code]??'Could not confirm the request. Refresh before trying again.'));
    });
    if(path==='news')account.news(id,data.variety,data.tv);
    else if(path==='login')account.login(id,data);
    else account.call(id,path,data===undefined?'':JSON.stringify(data));
  });
}
function signOut(){
  leaveRoom();
  authenticated=false;
  account?.logout();
  for(const callback of calls.values())callback(0,'');
  calls.clear();
}
function mergeSnapshot(remote){
  const titles=new Map(remote.titles.map(m=>[m.id,m]));
  const watched=new Set(remote.watched),progress={...remote.progress};
  const savedIds=new Set(remote.saved);
  const add=m=>{
    if(!/^tt\d+$/.test(m.id)||!['movie','series'].includes(m.type))return false;
    titles.set(m.id,{id:m.id,name:m.name,type:m.type});return true;
  };
  for(const m of saved)if(add(m))savedIds.add(m.id);
  for(const [id,h] of Object.entries(historyMap)){
    if(!add(h.m))continue;
    if(h.done)watched.add(id);
    if(h.length>0&&h.length<=604800&&(!progress[id]||progress[id].updated<h.time))
      progress[id]={at:Math.floor(h.at),length:Math.floor(h.length),updated:h.time,finished:h.done};
  }
  return {titles:[...titles.values()],saved:[...savedIds],watched:[...watched],progress};
}
function importSnapshot(snapshot){
  const titles=new Map(snapshot.titles.map(m=>[m.id,{...m,poster:'https://images.metahub.space/poster/small/'+m.id+'/img'}]));
  const next=saved.slice(),history={...historyMap};
  const existing=new Set(saved.map(m=>m.id));
  for(const id of snapshot.saved)if(!existing.has(id)&&titles.has(id))next.push(titles.get(id));
  const done=new Set(snapshot.watched);
  for(const id of new Set([...done,...Object.keys(snapshot.progress||{})])){
    const [base,s,e]=id.split(':'),m=titles.get(base),p=snapshot.progress?.[id];
    if(!m)continue;
    if(history[id] && (!p||history[id].time>=p.updated))continue;
    history[id]={m,season:s?Number(s):undefined,episode:e?Number(e):undefined,at:p?.at||0,
      length:p?.length||0,done:p?p.finished:true,time:p?.updated||0};
  }
  if(!write('library',next))return false;
  saved=next;
  if(!write('history',history))return false;
  historyMap=history;return true;
}
function accountPanel(){
  if(!account)return;
  const panel=el('section','','panel'),message=el('p'),buttons=el('div','','row');
  panel.append(el('h2','Cielata account'),buttons,message);
  if(!authenticated){
    message.textContent='Optional. Sign in for discussions and library sharing.';
    for(const create of [false,true]){
      buttons.append(btn(create?'Create account':'Sign in',async()=>{
        buttons.inert=true;
        try{
          await service('login',create);authenticated=true;render(scrollY);
        }catch(e){message.textContent=e.message}
        finally{buttons.inert=false}
      },create?'':'primary'));
    }
  }else{
    buttons.append(btn('Sign out',()=>{signOut();render(scrollY)}));
    message.textContent=privateMode?'Sharing is paused in private mode.':'Signed in for this session. Library sharing is manual.';
    if(!privateMode)buttons.append(btn('Merge library',()=>{
      const confirm=el('section','','panel');
      const epoch=viewer.id;
      confirm.append(el('h2','Merge with this account?'),el('p','This exchanges saved titles, watched status, playback positions and timestamps with Cielata and other devices on this account. The latest position wins. Local files, add-ons and bookmarks stay on this device.'),
        btn('Cancel',()=>confirm.remove()),btn('Agree and merge',async()=>{
          confirm.inert=true;message.textContent='Merging…';
          try{
            const remote=await service('');
            if(!confirm.isConnected||viewer.id!==epoch||privateMode)return;
            const snapshot=mergeSnapshot(remote.snapshot);
            await service('',{snapshot,revision:remote.revision});
            if(viewer.id===epoch&&authenticated){
              if(importSnapshot(snapshot))inform('Library merged');
              message.textContent='Cloud copy updated.';
            }
          }catch(e){message.textContent=e.message}
          finally{confirm.remove()}
        },'primary'));
      if(panel.querySelector('section'))return;
      panel.append(confirm);confirm.scrollIntoView();
    },'primary'));
  }
  main.append(panel);
}
function discussion(m){
  if(!account||!authenticated||privateMode)return;
  const panel=el('section','','panel'),tabs=el('div','','tabs'),body=el('div');
  panel.append(el('h2','Community'),tabs,body);main.append(panel);
  let channel='',version=0;
  function open(name){
    channel=name;
    tabs.replaceChildren(segments(['Spoiler-free comments','Reviews'],name==='reviews'?'Reviews':'Spoiler-free comments',v=>open(v==='Reviews'?'reviews':'comments')));
    const form=el('section','','composer'),text=el('textarea'),message=el('p'),list=el('div'),review=channel==='reviews';
    let rating=read('ratings',{})[m.id]||0,replyTo='';
    const replying=el('div','','row');form.append(replying);
    text.placeholder=review?'Write a review…':'Add a spoiler-free comment…';
    text.maxLength=750;text.rows=3;text.setAttribute('aria-label',text.placeholder);
    const submit=btn(review?'Post review':'Comment',()=>run('post'),'primary');
    if(review){
      const stars=el('div','','stars');
      function draw(){
        stars.replaceChildren(el('span','Rating'));
        for(let i=1;i<=5;i++)stars.append(btn(i<=rating?'★':'☆',()=>{rating=i;draw()}));
      }
      draw();form.append(stars,el('p','Reviews may contain spoilers.'));
    }
    form.append(text,submit);body.replaceChildren(form,message,list);
    async function run(action,id){
      if(action==='post'&&(!text.value.trim()||(review&&!rating))){message.textContent='Complete your post first.';return}
      const ticket=++version;
      body.inert=true;message.textContent='';
      try{
        const data=await service('discussion',{media:m.id,action,channel,id,seconds:0,...(action==='post'?{body:(replyTo?'[Reply #'+replyTo+']\n':'')+text.value.trim(),score:rating*2}:{})});
        if(ticket!==version||!body.isConnected)return;
        if(action==='post'){text.value='';replyTo='';replying.replaceChildren()}
        list.replaceChildren();
        for(const post of data.posts){
          const row=el('article','','post'),controls=el('div','','tabs');
          row.append(el('small',(post.mine?'You':'@'+post.handle)+(review?' · '+post.score/2+'/5':'')),el('p',post.body));
          if(!review)controls.append(btn('Reply',()=>{
            replyTo=/^\[Reply #(\d+)\]\n/.exec(post.body)?.[1]||post.id;
            replying.replaceChildren(el('span','Replying to @'+post.handle),btn('Cancel',()=>{replyTo='';replying.replaceChildren()}));
            text.focus();text.scrollIntoView({block:'center'});
          }));
          if(post.mine)controls.append(btn('Delete',()=>run('delete',String(post.id))));
          else controls.append(btn((post.liked?'Unlike':'Like')+' · '+post.likes,()=>run(post.liked?'unlike':'like',String(post.id))),btn('Report',()=>run('report',String(post.id))));
          row.append(controls);list.append(row);
        }
        if(!data.posts.length)message.textContent='No posts yet.';
      }catch(e){message.textContent=e.message}
      finally{if(ticket===version)body.inert=false}
    }
    run('list');
  }
  tabs.append(btn('Spoiler-free comments',()=>open('comments')),btn('Reviews',()=>open('reviews')));
}
let room=null;
function partyKey(){
  return [...crypto.getRandomValues(new Uint8Array(16))].map(n=>n.toString(16).padStart(2,'0')).join('');
}
function partyVideo(r){
  return playing&&playing.id===(r.title?.episode||r.title?.id)?playing.video:null;
}
function leaveRoom(){
  const r=room;if(!r)return;
  room=null;clearTimeout(r.timer);
  service('room',{action:'leave',name:r.name,code:r.code}).catch(()=>{});
}
async function tick(r){
  if(r!==room)return;
  const video=partyVideo(r),text=r.queue.shift();
  const data={action:r.creating?'create':'tick',code:r.code,name:r.name,text};
  if(r.creating)data.title=r.title;
  if(r.host)data.clock={ready:!!video&&video.readyState>=2,playing:!!video&&!video.paused,pos:video?.currentTime||0};
  try{
    const result=await service('room',data);
    if(r!==room)return;
    r.title=result.title;r.creating=false;r.info=result;r.failures=0;
    const v=partyVideo(r);
    if(!r.host&&v&&v.readyState>=2){
      if(result.clock.ready&&Math.abs(v.currentTime-result.clock.pos)>2)v.currentTime=result.clock.pos;
      if(!result.clock.ready||!result.clock.playing)v.pause();
      else if(v.paused)v.play().catch(()=>{});
    }
    if(!r.started){r.started=true;render()}
    r.update?.();
  }catch(e){
    if(r!==room)return;
    if(!r.started||++r.failures>3){
      room=null;inform(e.message||'Room unavailable');render();return;
    }
    if(!r.host)partyVideo(r)?.pause();
    inform(text?'Message unconfirmed. Check room chat.':'Reconnecting to room…');
  }
  if(r===room)r.timer=setTimeout(()=>tick(r),r.failures?4000:1800);
}
function partyPage(){
  main.append(el('h1','Watch party'));
  if(!authenticated||privateMode){
    main.append(el('p',privateMode?'Turn off private mode in Settings to join a party.':'Sign in from Settings to watch together.'),
      btn('Settings',()=>{tab='Settings';render()}));return;
  }
  if(room){
    if(!room.started){main.append(el('div','','loading'),btn('Cancel',()=>{leaveRoom();render()}));return}
    const r=room,t=r.title,panel=el('section','','panel'),people=el('p'),chat=el('section','','chat');
    const invite=el('input');invite.readOnly=true;invite.value='cielata://online/'+r.code;invite.setAttribute('aria-label','Private invite');
    invite.onclick=()=>invite.select();
    const title={name:t.name,id:t.id,type:t.kind};
    const ep=t.episode?.split(':');
    const v=ep?.length===3?{season:Number(ep[1]),episode:Number(ep[2])}:null;
    const actions=el('div','','row');
    actions.append(playButton(title,v));addSources(actions,title,v);
    panel.append(el('small',r.host?'HOST':'GUEST'),el('h2',t.name+(v?' · S'+v.season+' E'+v.episode:'')),people,
      el('p','Each viewer chooses their own video. The host controls playback.'),actions,
      el('small','PRIVATE INVITE'),invite,btn(r.host?'End party':'Leave party',()=>{leaveRoom();render()}));
    const form=el('form'),input=el('input');input.placeholder='Message the room';input.maxLength=300;
    form.append(input,el('button','Send','primary'));
    form.onsubmit=e=>{e.preventDefault();if(input.value.trim()&&r.queue.length<5){r.queue.push(input.value.trim());input.value=''}};
    main.append(panel,el('h2','Room chat'),chat,form);
    r.update=()=>{
      if(!panel.isConnected)return;
      people.textContent=Object.values(r.info.people).join(' · ');
      const follow=chat.scrollHeight-chat.clientHeight-chat.scrollTop<28;
      chat.replaceChildren(...r.info.chat.map(([who,text])=>el('p',who+' · '+text)));
      if(follow)chat.scrollTop=chat.scrollHeight;
    };r.update();return;
  }
  const panel=el('section','','panel'),name=el('input'),invite=el('input');
  name.value=viewer.name;name.maxLength=24;name.setAttribute('aria-label','Display name');
  invite.placeholder='Paste a cielata://online/ invite';invite.setAttribute('aria-label','Invite link');
  panel.append(el('h2','Join friends'),el('p','Your display name, messages and playback timing are shared through Cielata. Invites are private.'),
    name,invite,btn('Join party',()=>{
      const match=/^cielata:\/\/online\/([a-f0-9]{32})$/.exec(invite.value.trim());
      if(!match||!name.value.trim())return inform('Check the invite link and display name');
      room={name:name.value.trim(),code:match[1],host:false,queue:[],failures:0};render();tick(room);
    },'primary'));
  main.append(panel,el('h2','Host a party'),el('p','Choose a movie or episode, then tap Watch party.'));
}
function hostButton(actions,m,v){
  if(!authenticated||privateMode||room)return;
  actions.append(btn('Watch party',()=>{
    const ask=el('section','','panel confirm');
    ask.append(el('p','Host as '+viewer.name+'? Share this title, display name, timing and room messages with invited viewers. Hosting replaces any existing party on this account.'),
      btn('Cancel',()=>ask.remove()),btn('Start party',()=>{
        room={code:partyKey(),host:true,creating:true,name:viewer.name,queue:[],failures:0,
          title:{name:m.name,kind:m.type,id:m.id,episode:v?identify(m,v):''}};
        tab='Party';detail=null;render();tick(room);
      },'primary'));
    if(!actions.querySelector('.confirm'))actions.append(ask);
  },'host'));
}