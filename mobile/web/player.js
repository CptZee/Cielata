'use strict';
let playing=null;
const clock=t=>[Math.floor(t/3600),Math.floor(t/60)%60,Math.floor(t)%60].map(n=>String(n).padStart(2,'0')).join(':');
function chooseFile(accept,done){
  if(choosing||viewer.kid)return;
  const input=el('input');input.type='file';input.accept=accept;
  input.onchange=()=>{if(input.files[0])done(input.files[0])};
  input.click();
}
function pickVideo(m,v){
  const id=viewer.id;
  chooseFile('video/*',file=>{
    if(viewer.id!==id)return;
    if(!m||m.type==='local')m={id:'file:'+file.name+':'+file.size,name:file.name,type:'local'};
    playFile(file,m,v);
  });
}
function playButton(m,v){
  const p=historyMap[identify(m,v)];
  return btn(p?.at&&!p.done?'Resume at '+clock(p.at):'Play local file',()=>pickVideo(m,v),'primary');
}
function stopVideo(){playing?.close()}
function playerBack(){
  if(!playing||playing.mini)return false;
  if(prefs.mini)playing.minimize();else stopVideo();
  return true;
}
window.pauseVideo=()=>playing?.video.pause();
window.pipUnavailable=()=>inform('Picture-in-picture is unavailable');
window.pipChanged=active=>playing?.box.classList.toggle('pip',active);
function parseSubtitles(text){
  const cues=[];
  const seconds=t=>t.replace(',','.').split(':').reduce((n,s)=>n*60+Number(s),0);
  for(const chunk of text.replace(/\r/g,'').split(/\n\s*\n/)){
    const lines=chunk.split('\n'),i=lines.findIndex(l=>l.includes('-->'));
    if(i<0)continue;
    const [a,b]=lines[i].split('-->').map(s=>seconds(s.trim().split(/\s/)[0]));
    const body=lines.slice(i+1).join('\n').replace(/<[^>]+>/g,'');
    if(Number.isFinite(a)&&Number.isFinite(b)&&a>=0&&b>a&&body)cues.push({a,b,body});
  }
  return cues.sort((x,y)=>x.a-y.a);
}
function playFile(file,m,v,token,pack=null,sourceKey=null){
  if(choosing || (viewer.kid&&!sharedDownloads(m).some(x=>'offline/'+x.name===token&&identify(m,x.v)===identify(m,v))))return;
  stopVideo();
  cancelTorrent();
  const torrent=token?.startsWith('swarm/');
  const id=identify(m,v),previous=historyMap[id],url=torrent||token?.startsWith('offline/')?'/'+token:token?'/approved/'+token:URL.createObjectURL(file);
  const box=el('section','','screen'),video=el('video'),caption=el('div','','caption');
  const top=el('div','','playerTop'),bottom=el('div','','playerBottom'),controls=el('div','','transport');
  const seek=el('input'),time=el('small'),message=el('p','','playMessage'),drawer=el('section','','drawer');
  const label=m.name+(v?' · S'+v.season+' E'+v.episode+' · '+(v.title||v.name||''):'');
  let cues=[],hideTimer,last=0,closed=false,subtitles=true;
  const state=playing={id,video,box,torrent,mini:false,close,minimize};
  const peers=el('small','','peerStats');
  function syncStats(){
    peers.textContent='';
    if(torrent)torrents.statistics?.(token.slice(6),!!prefs.stats);
  }
  state.peerStats=(key,data)=>{
    if(!torrent||!prefs.stats||token!=='swarm/'+key)return;
    const [count,down,up]=data.split(',').map(Number);
    const rate=n=>n<1048576?Math.round(n/1024)+' KB/s':(n/1048576).toFixed(1)+' MB/s';
    peers.textContent=count+' peers · ↓ '+rate(down)+' · ↑ '+rate(up);
  };
  syncStats();
  const native=()=>window.CielataPlayer?.state(!closed&&!video.paused,!closed&&!state.mini);
  function save(){
    if(!Number.isFinite(video.duration)||video.currentTime<=0)return;
    remember(m,v,video.currentTime,video.duration,video.ended||video.currentTime/video.duration>=.95);
  }
  function close(){
    if(closed)return;
    endScrub();clearNext();save();closed=true;context?.close();clearTimeout(hideTimer);video.pause();
    video.removeAttribute('src');video.load();if(torrent)torrents.stop(token.slice(6));else if(token)bridge.release(token);else URL.revokeObjectURL(url);
    box.remove();document.body.classList.remove('watching');playing=null;native();
  }
  function minimize(){
    endScrub();drawer.hidden=true;state.mini=true;box.classList.add('mini');document.body.classList.remove('watching');native();
  }
  function expand(){
    state.mini=false;box.classList.remove('mini');document.body.classList.add('watching');native();wake();
  }
  function wake(){
    box.classList.remove('idle');clearTimeout(hideTimer);
    if(pointer===null&&!video.paused&&!state.mini&&drawer.hidden)hideTimer=setTimeout(()=>box.classList.add('idle'),3500);
  }
  function seekTo(t){if(Number.isFinite(video.duration)){video.currentTime=Math.max(0,Math.min(t,video.duration));wake()}}
  function start(){video.play().catch(()=>{if(!closed)message.textContent='Tap Play or choose a compatible video file.'})}
  function toggle(){if(video.paused)start();else video.pause()}
  const skip=btn('Skip',()=>{if(skip.to)seekTo(skip.to)},'skip');
  skip.hidden=true;
  const timings=read('timings',{}),ranges=timings[id]||{};
  let offset=0,context,bands,voice,retried=false,retryPosition=null;
  function adjust(){
    if(!context)return;
    const gains=prefs.gains||[];
    bands.forEach((band,i)=>band.gain.value=prefs.eq?(gains[i]||0):0);
    voice.gain.value=prefs.dialogue?5:0;
  }
  function activateAudio(){
    if(!window.AudioContext)return;
    if(!context){
      context=new AudioContext();
      const source=context.createMediaElementSource(video);
      bands=[80,250,1000,4000,12000].map(hz=>{
        const band=context.createBiquadFilter();
        band.type='peaking';band.frequency.value=hz;band.Q.value=1.1;return band;
      });
      voice=context.createBiquadFilter();voice.type='peaking';voice.frequency.value=2200;voice.Q.value=.7;
      let node=source;
      for(const effect of [...bands,voice]){node.connect(effect);node=effect}
      node.connect(context.destination);
    }
    context.resume().catch(()=>inform('Audio effects unavailable'));adjust();
  }
  function extras(){
    if(cues.length){
      const line=el('div','','row'),value=el('span');
      const shift=d=>{offset=Math.round((offset+d)*10)/10;value.textContent=offset+' s';update()};
      shift(0);line.append(btn('−0.5 s',()=>shift(-.5)),value,btn('+0.5 s',()=>shift(.5)));
      drawer.append(el('h2','Subtitle delay'),line);
    }
    const tracks=Array.from(video.audioTracks||[]);
    if(tracks.length>1){
      drawer.append(el('h2','Audio track'));
      for(const track of tracks){
        const b=btn(track.label||track.language||'Audio',()=>{
          tracks.forEach(t=>t.enabled=t===track);
          if(track.language){prefs.audio=track.language;write('preferences',prefs)}
          showTools();
        });
        b.setAttribute('aria-pressed',String(track.enabled));drawer.append(b);
      }
    }
    const opts=el('section');
    opts.append(el('h2','Playback extras'));
    for(const [field,name] of Object.entries({bigSubs:'Larger subtitles',stats:'Buffer statistics',mini:'Keep playing while browsing',retry:'Retry a failed stream once',autoSkip:'Auto-skip marked segments',dialogue:'Dialogue boost',eq:'Equalizer'})){
      opts.append(option(name,prefs,field,()=>{
        write('preferences',prefs);applyPrefs();
        if(field==='dialogue'||field==='eq')activateAudio();
        if(field==='stats'){syncStats();update()}
        if(field==='eq')showTools();
      }));
    }
    if(prefs.eq){
      const values=prefs.gains??=[0,0,0,0,0];
      ['80 Hz','250 Hz','1 kHz','4 kHz','12 kHz'].forEach((freq,i)=>{
        const slider=el('input'),line=el('label','','band'),text=el('small',values[i]+' dB');
        slider.type='range';slider.min=-10;slider.max=10;slider.value=values[i];
        slider.oninput=()=>{values[i]=Number(slider.value);text.textContent=slider.value+' dB';adjust()};
        slider.onchange=()=>write('preferences',prefs);
        line.append(el('span',freq),slider,text);opts.append(line);
      });
    }
    drawer.append(opts,el('h2','Skip timing'),el('p','Pause at a boundary and set its time for this video.'));
    const actions=el('div','','tabs');
    for(const [key,name] of Object.entries({start:'Intro start',end:'Intro end',outro:'Credits'})){
      actions.append(btn(name+(ranges[key]!=null?' · '+clock(ranges[key]):''),()=>{
        ranges[key]=Math.floor(video.currentTime);timings[id]=ranges;
        if(!privateMode)write('timings',timings);showTools();
      }));
    }
    actions.append(btn('Reset',()=>{
      for(const k of Object.keys(ranges))delete ranges[k];
      if(!privateMode){delete timings[id];write('timings',timings)}showTools();
    }));
    drawer.append(actions);
    if(authenticated&&!privateMode&&m.type!=='local'){
      const runtime=Math.floor(video.duration);
      const use=data=>{
        for(const segment of data.segments||[]){
          if(segment.votes<2)continue;
          if(segment.kind==='intro'){ranges.start=segment.start;ranges.end=segment.end}
          if(segment.kind==='outro')ranges.outro=segment.start;
        }
        showTools();
      };
      drawer.append(el('p','Shared timing requests send this title or episode ID and duration. Sharing also sends your marked times. Only timings with two or more matching votes are loaded.'));
      const share=async(kind,start,end)=>{
        try{
          const data=await service('timings',{media:id,runtime,action:kind?'submit':'list',kind,start,end});
          if(closed)return;
          if(!kind)use(data);
          inform(kind?'Timing shared':data.segments.some(x=>x.votes>=2)?'Timings loaded':'No matching timings yet');
        }catch(e){inform(e.message)}
      };
      drawer.append(btn('Load community timings',()=>share()));
      if(ranges.end>(ranges.start||0))drawer.append(btn('Share intro',()=>share('intro',ranges.start||0,ranges.end)));
      if(ranges.outro>0)drawer.append(btn('Share credits',()=>share('outro',ranges.outro,runtime)));
    }
  }
  function showPack(){
    if(!pack||room||viewer.kid)return;
    clearNext();drawer.hidden=false;wake();
    drawer.replaceChildren(btn('Done',()=>{drawer.hidden=true;wake()},'primary'),el('h2','Torrent files'));
    torrentPicker(drawer,pack,f=>{
      const tag=episodeTag(f.name);
      const series=m.type==='series'&&tag;
      const episode=series?m.videos?.find(e=>e.season===tag.season&&e.episode===tag.episode)||{...tag,title:f.name}:null;
      drawer.replaceChildren(el('h2','Switch video?'),el('p',f.name),el('p','This stops the current session and requests permission again.'),
        btn('Cancel',showPack),btn('Stop and switch',()=>{
          if(room||closed)return;
          close();
          beginTorrent(main,pack.hash,'',series?m:null,episode,f.index);
        },'primary'));
      drawer.scrollTop=0;
    },pack.selected.index);
    drawer.scrollTop=0;
  }
  function showTools(){
    clearNext();
    drawer.hidden=false;wake();drawer.replaceChildren(btn('Done',()=>{drawer.hidden=true;wake()},'primary'),el('h2','Playback speed'));
    const speeds=el('div','','tabs');
    for(const rate of [.5,.75,1,1.25,1.5,2]){
      const b=btn(rate+'×',()=>{video.playbackRate=rate;showTools()});
      b.setAttribute('aria-pressed',String(video.playbackRate===rate));speeds.append(b);
    }
    if(!viewer.kid&&bridge&&m.type!=='local'&&enabledStreams().length){
      drawer.append(btn('Change source',()=>{
        const panel=el('section','','sourceList');
        drawer.replaceChildren(btn('Back to playback settings',showTools),panel);
        sourcePanel(panel,m,v,enabledStreams());drawer.scrollTop=0;
      }));
    }
    if(nextFile())drawer.append(btn('Play next episode',playNext,'primary'));
    if(v&&token?.startsWith('offline/')&&!viewer.kid)drawer.append(option('Autoplay next download',prefs,'autoNext',()=>write('preferences',prefs)));
    if(viewer.kid){drawer.append(speeds,btn('Start over',()=>{seekTo(0);drawer.hidden=true;start()}));return}
    drawer.append(speeds,btn('Start over',()=>{seekTo(0);drawer.hidden=true;start()}),el('h2','Subtitles'));
    drawer.append(btn('Load SRT or VTT',()=>chooseFile('.srt,.vtt',async f=>{
      if(f.size>2000000)return inform('Subtitle file is too large');
      try{
        const parsed=parseSubtitles(await f.text());if(!parsed.length)throw Error();
        cues=parsed;subtitles=true;update();showTools();
      }catch{inform('Cannot read subtitles')}
    })));
    subtitleSources(drawer,m,id,parsed=>{cues=parsed;subtitles=true;update();showTools()});
    if(cues.length)drawer.append(btn(subtitles?'Turn off':'Turn on',()=>{subtitles=!subtitles;update();showTools()}));
    if(!privateMode){
      const form=el('form'),name=el('input');name.placeholder='Optional label';name.maxLength=60;
      form.append(name,el('button','Bookmark','primary'));
      form.onsubmit=e=>{
        e.preventDefault();
        (marks[id]??=[]).push({at:video.currentTime,label:name.value.trim()});
        write('marks',marks);showTools();
      };
      drawer.append(el('h2','Bookmarks'),form);
      (marks[id]||[]).forEach((mark,i)=>{
        const row=el('div','','row');
        row.append(btn(clock(mark.at)+' '+mark.label,()=>{seekTo(mark.at);drawer.hidden=true;wake()}),
          btn('Remove',()=>{marks[id].splice(i,1);write('marks',marks);showTools()}));
        drawer.append(row);
      });
    }
    extras();
  }
  function update(){
    const now=video.currentTime,duration=video.duration;
    if(!Number.isFinite(duration))return;
    seek.max=duration;if(pointer===null)seek.value=now;
    let ahead=0;
    for(let i=0;i<video.buffered.length;i++)if(video.buffered.start(i)<=now&&video.buffered.end(i)>=now)ahead=video.buffered.end(i)-now;
    time.textContent=clock(now)+' / '+clock(duration)+(prefs.stats?' · '+Math.round(ahead)+'s buffered':'');
    caption.textContent=subtitles?cues.filter(c=>c.a<=now-offset&&c.b>now-offset).map(c=>c.body).join('\n'):'';
    const intro=now>=(ranges.start||0)&&now<ranges.end&&ranges.end<duration;
    const outro=now>=ranges.outro&&now<duration-.05;
    skip.hidden=!(intro||outro);
    if(!skip.hidden){
      skip.textContent=intro?'Skip intro':'Skip credits';skip.to=intro?ranges.end:duration;
      if(prefs.autoSkip&&!video.paused&&!video.seeking)video.currentTime=skip.to;
    }
    if(Date.now()-last>5000){save();last=Date.now()}
  }
  video.playsInline=true;video.onclick=()=>state.mini?expand():wake();
  video.onloadedmetadata=()=>{
    const tracks=Array.from(video.audioTracks||[]);
    const chosen=tracks.find(t=>t.language===prefs.audio)||tracks.find(t=>/^en(g)?(-|$)/i.test(t.language));
    if(chosen)tracks.forEach(t=>t.enabled=t===chosen);
    if(retryPosition!==null){seekTo(retryPosition);retryPosition=null}
    else if(previous&&!previous.done&&Math.abs(previous.length-video.duration)<3)seekTo(previous.at);
    update();
  };
  video.ontimeupdate=update;
  video.onerror=()=>{
    if(closed)return;
    if(token?.startsWith('video-')&&prefs.retry&&!retried&&[2,4].includes(video.error?.code)){
      retried=true;retryPosition=video.currentTime||0;video.load();start();return;
    }
    if(torrent){torrents.stop(token.slice(6));message.textContent='Torrent stalled or unsupported codec. Close and try another source.';wake();return}
    message.textContent='Unable to play. Try a direct MP4 with H.264 and AAC or another source.';
    wake();
  };
  const upcoming=el('section','','upcoming');
  upcoming.hidden=true;
  let countdown;
  function nextFile(){
    if(!v||!token?.startsWith('offline/')||room||closed||choosing)return;
    const files=viewer.kid?sharedDownloads(m):read('downloads',[]);
    return files.find(x=>x.m.id===m.id&&x.v&&Number(x.v.season)===Number(v.season)&&
      Number(x.v.episode)===Number(v.episode)+1);
  }
  function clearNext(){
    clearInterval(countdown);
    upcoming.hidden=true;
    upcoming.replaceChildren();
  }
  function playNext(){
    const next=nextFile();
    clearNext();
    if(!next)return;
    playFile(null,next.m,next.v,'offline/'+next.name);
  }
  function offerNext(){
    clearNext();
    const next=nextFile();
    if(!next)return;
    drawer.hidden=true;
    const ep=next.v,info=el('small','Up next'),actions=el('div','','row');
    actions.append(btn('Play next',playNext,'primary'),btn('Dismiss',clearNext));
    upcoming.append(info,el('strong','S'+ep.season+' · E'+ep.episode+(ep.title?'  '+ep.title:'')),actions);
    upcoming.hidden=false;
    if(!prefs.autoNext||viewer.kid||state.mini||document.hidden||box.classList.contains('pip'))return;
    let remaining=8;
    info.textContent='Up next in '+remaining+'s';
    countdown=setInterval(()=>{
      if(state.mini||document.hidden||!drawer.hidden||room||!video.ended||box.classList.contains('pip')){
        clearInterval(countdown);info.textContent='Up next';return;
      }
      if(--remaining===0){playNext();return}
      info.textContent='Up next in '+remaining+'s';
    },1000);
  }
  video.onended=()=>{
    save();wake();
    if(torrent){close();render(scrollY);inform('Playback finished · Torrent stopped');return}
    offerNext();
  };
  video.onseeking=clearNext;
  const pause=btn('Play',toggle,'primary');
  video.onplay=()=>{clearNext();pause.textContent='Pause';message.textContent='';wake();native()};
  video.onpause=()=>{pause.textContent='Play';if(!closed){save();wake();native()}};
  top.append(btn('‹ Back',()=>{playerBack();render(scrollY)}),el('strong',label),btn('Close',()=>{close();render(scrollY)}));
  seek.type='range';seek.min=0;seek.step=.1;seek.value=0;seek.setAttribute('aria-label','Playback position');
  let pointer=null,frame=null;
  const preview=el('div','','scrubPreview'),stamp=el('strong');
  preview.hidden=true;preview.append(stamp);
  function updatePreview(){
    const target=Number(seek.value);
    stamp.textContent=clock(target);
    const x=seek.offsetLeft+seek.offsetWidth*target/video.duration;
    const margin=preview.offsetWidth/2+8;
    preview.style.left=Math.max(margin,Math.min(bottom.clientWidth-margin,x))+'px';
    if(frame&&frame.readyState>=1&&!frame.seeking&&Math.abs(frame.currentTime-target)>.05)
      frame.currentTime=target;
  }
  function endScrub(commit=false){
    if(pointer===null)return;
    pointer=null;preview.hidden=true;
    if(frame){
      frame.onloadedmetadata=frame.onseeked=frame.onerror=null;
      frame.removeAttribute('src');frame.load();frame.remove();frame=null;
    }
    if(commit)seekTo(Number(seek.value));
    else{seek.value=video.currentTime;wake()}
  }
  seek.onpointerdown=e=>{
    if(pointer!==null||e.button!==0||!(video.duration>0&&Number.isFinite(video.duration)))return;
    pointer=e.pointerId;seek.setPointerCapture(pointer);wake();
    preview.hidden=false;
    // Only local media can open a second decoder without another network request.
    if(!token||token.startsWith('offline/')){
      frame=el('video');frame.muted=true;frame.playsInline=true;
      frame.onloadedmetadata=frame.onseeked=updatePreview;
      frame.onerror=()=>{frame.hidden=true};
      preview.prepend(frame);frame.src=url;
    }
    updatePreview();
  };
  seek.oninput=()=>pointer===null?seekTo(Number(seek.value)):updatePreview();
  seek.onpointerup=e=>{if(e.pointerId===pointer)endScrub(true)};
  seek.onpointercancel=seek.onlostpointercapture=e=>{if(e.pointerId===pointer)endScrub()};
  controls.append(btn('−10',()=>seekTo(video.currentTime-10)),pause,btn('+10',()=>seekTo(video.currentTime+10)),btn('More',showTools));
  if(window.CielataPlayer)controls.append(btn('PiP',()=>window.CielataPlayer.pictureInPicture()));
  if(pack?.files.length>1&&!room)top.insertBefore(btn('Files',showPack),top.lastElementChild);
  bottom.append(peers,time,seek,controls,preview);
  drawer.hidden=true;
  const mini=el('div','','miniTools');
  mini.append(btn('Restore',expand),btn('Play / pause',toggle),btn('Stop',()=>{close();render(scrollY)}));
  box.append(video,caption,message,skip,top,bottom,upcoming,drawer,mini);document.body.append(box);
  box.onpointerdown=wake;
  if(torrent){
    video.onwaiting=()=>{message.textContent='Buffering from peers…'};
    video.onplaying=()=>{message.textContent=''};
  }
  if(sourceKey&&!privateMode)video.addEventListener('playing',()=>{
    if(closed||privateMode||playing!==state)return;
    const last=read('lastSources',{});
    last[id]=sourceKey;
    write('lastSources',last);
  },{once:true});
  video.src=url;if(prefs.eq||prefs.dialogue)activateAudio();expand();start();
}
window.addEventListener('pagehide',()=>{cancelTorrent();stopVideo()});
