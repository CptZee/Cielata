const {chromium}=require('playwright');
const assert=require('node:assert/strict');
const path=require('node:path');
const base='https://app.cielata.invalid/';
(async()=>{
 const browser=await chromium.launch();
 try{
  const page=await browser.newPage({viewport:{width:360,height:760},isMobile:true,hasTouch:true});
  const errors=[],calls=[];
  page.on('pageerror',e=>errors.push(e.message));
  page.setDefaultTimeout(4000);
  await page.addInitScript(()=>{
    window.acceptHost=false;
    window.swarmCalls=[];
    window.CielataTorrents={
      begin(id,hash,encoded){
        swarmCalls.push(['begin',hash,encoded.length]);
        if(!window.allowPeers)return torrentResult(id,'error','Torrent cancelled');
        torrentResult(id,'hash',hash||'a'.repeat(40));
        torrentResult(id,'files',JSON.stringify([{index:2,name:'Pilot.S01E01.webm'},{index:5,name:'Finale.S02E03.webm'}]));
      },
      statistics(id,enabled){if(enabled)torrentResult(id,'stats','6,2097152,1024')},
      select(id,index){swarmCalls.push(['select',index]);torrentResult(id,'ready','Video.webm')},
      stop(id){swarmCalls.push(['stop'])}
    };
    window.CielataProviders={
      external(url){window.externalLink=url},
      authorize(id,url,media){
        const token=url.endsWith('.torrent')?'torrent':media?'video':url.endsWith('manifest.json')?'manifest':'sources';
        window.providerResult(id,window.acceptHost?token:'');
      },
      caption(id){window.providerResult(id,'caption')},
      download(id){setTimeout(()=>window.providerResult(id,'sample.webm'),50);return true},
      removeVideo(){return true},
      release(){},reset(){},seal(){return 'encrypted'},open(){return 'https://provider.example/manifest.json'}
    };
  });
  await page.route('**/*',route=>{
    const url=route.request().url();
    if(url.startsWith(base+'swarm/')||url===base+'offline/sample.webm'){
      const bytes=require('node:fs').readFileSync(path.join(__dirname,'../target/mobile/fixture.webm'));
      const range=route.request().headers().range;
      const start=range?Number(range.split('=')[1].split('-')[0]):0;
      return route.fulfill({status:range?206:200,contentType:'video/webm',
        headers:{'accept-ranges':'bytes','content-range':'bytes '+start+'-'+(bytes.length-1)+'/'+bytes.length},
        body:bytes.subarray(start)});
    }
    if(url.startsWith(base+'approved/')){
      calls.push(url);
      if(url.endsWith('caption'))return route.fulfill({body:'WEBVTT\\n\\n00:00:00.000 --> 00:00:30.000\\nSample caption'.replaceAll('\\n','\n')});
      if(url.endsWith('torrent'))return route.fulfill({body:'fixture'});
      if(url.endsWith('video'))return route.fulfill({contentType:'video/webm',path:path.join(__dirname,'../target/mobile/fixture.webm')});
      if(url.endsWith('manifest'))return route.fulfill({json:{name:'Fixture',resources:['stream','subtitles']}});
      return route.fulfill({json:{subtitles:[{lang:'eng',url:'https://subs.example/english.vtt'}],streams:[{title:'Torrent fixture',description:'1080p x265 English 👤 28 💾 3.8 GB',name:'HDR',fileIdx:5,infoHash:'a'.repeat(40)},{title:'Sample',url:'https://video.example/sample.webm'},{url:'http://bad.example'},{title:'Torrent file link',url:'https://files.example/small.torrent'},{title:'Browser offer',externalUrl:'https://watch.example/movie'},
        ...Array.from({length:51},(_,i)=>({title:'Clip '+i+' SD',infoHash:'c'.repeat(40),fileIdx:i})),
        {title:'Late match',behaviorHints:{filename:'Movie.1920x1080.H.264',videoSize:536870912},seeders:'11',infoHash:'d'.repeat(40)}]}});
    }
    if(url.startsWith(base)){
      const file=url.slice(base.length);
      return route.fulfill({path:path.join(__dirname,file==='cielata.png'?'../assets':'web',file)});
    }
    const meta={id:'tt234',name:'Test movie',type:'movie',description:'Movie description'};
    return route.fulfill({headers:{'access-control-allow-origin':'*'},json:{meta,metas:[meta]}});
  });
  await page.goto(base+'index.html');
      await page.getByText('Agree and continue',{exact:true}).click();
      await page.waitForSelector('#viewer');
  const click=name=>page.getByRole('button',{name,exact:true}).click();
  await click('Enable Cinemeta');await click('Settings');
  await page.getByLabel('Add-on manifest URL').fill('https://provider.example/manifest.json');
  await click('Install');await page.getByText(/Could not install/).waitFor();
  assert.equal(calls.length,0);
  await page.evaluate(()=>window.acceptHost=true);
  await click('Install');await page.getByText('Fixture').waitFor();
  assert.equal(await page.evaluate(()=>localStorage.providers.includes('manifest.json')),false);
  await click('Home');await click('Test movie');await click('Sources');await click('Fixture');
  await page.getByText('Sample').waitFor();
  const panel=page.locator('main .sourceList').first();
  await panel.getByText('Popular').waitFor();
  await panel.getByLabel('Quality',{exact:true}).selectOption({label:'1080p'});
  await panel.getByLabel('Source type').selectOption({label:'Torrent'});
  await page.getByText('Late match').waitFor();
  assert.equal(await panel.locator('.streamCard').count(),2);
  await click('Advanced filters');
  await panel.getByLabel('Minimum seeders').fill('20');
  await panel.getByLabel('Maximum GB').fill('4');
  await panel.getByLabel('HDR or Dolby Vision').check();
  await panel.getByLabel('Codec (HEVC, AV1…)').fill('H.265');
  await panel.getByLabel('Language keyword').fill('english');
  await panel.getByLabel('Filter by provider, language, codec…').fill('Fixture ENGLISH');
  assert.equal(await panel.locator('.streamCard').count(),1);
  await panel.getByText('Torrent fixture').waitFor();
  await panel.getByLabel('Minimum seeders').fill('29');
  assert.equal(await panel.locator('.streamCard').count(),0);
  await panel.getByLabel('Minimum seeders').fill('20');
  await panel.getByLabel('Maximum GB').fill('3');
  assert.equal(await panel.locator('.streamCard').count(),0);
  await panel.getByLabel('Maximum GB').fill('4');
  await panel.getByLabel('Exclude keywords, comma separated').fill('cam, English');
  assert.ok(await panel.locator('.smartSource').isHidden());
  await panel.getByLabel('Exclude keywords, comma separated').fill('');
  for(const width of [320,390,768]){
    await page.setViewportSize({width,height:760});
    assert.ok(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth),'filter layout '+width);
  }
  await page.screenshot({path:'target/mobile/sources.png'});
  await click('Clear filters');
  await panel.getByLabel('Source type').selectOption({label:'External'});
  await panel.getByText('Browser offer').click();
  assert.equal(await page.evaluate(()=>window.externalLink),'https://watch.example/movie');
  assert.ok(await panel.locator('.smartSource').isHidden());
  await click('Clear filters');
  await panel.getByLabel('Source type').selectOption({label:'Direct'});
  assert.ok(await panel.locator('.smartSource').isVisible());
  assert.equal(calls.length,2);
  await page.evaluate(()=>window.acceptHost=false);
  await page.getByText('Sample').click();
  assert.equal(calls.length,2);
  await page.evaluate(()=>window.acceptHost=true);
  await panel.locator('.smartSource').click();
  await page.waitForFunction(()=>document.querySelector('video')?.currentTime>0);
  await click('More');await click('Change source');
  const drawer=page.locator('.drawer');
  assert.equal(await drawer.getByLabel('Source type').inputValue(),'2');
  await drawer.getByText('Fixture',{exact:true}).click();
  await drawer.getByText('Last used').waitFor();
  await drawer.getByText('Clear filters').click();
  await click('Back to playback settings');await click('Find on Fixture');await click('eng · subs.example');
  await click('Done');await page.getByText('Sample caption').waitFor();
  await click('Close');
  await click('Sources');await click('Fixture');await click('Download');
  await page.getByText('Available offline').waitFor();
  const before=calls.length;
  await click('Library');await page.locator('main>.row').getByText('Test movie').first().click();
  await page.waitForFunction(()=>document.querySelector('video')?.currentTime>0);
  await click('+10');
  await page.waitForFunction(()=>document.querySelector('video')?.currentTime>9);
  await click('Close');await click('Remove');await click('Remove file');
  assert.equal(calls.length,before);
  assert.equal(await page.getByText('Downloads',{exact:true}).count(),0);
  const magnet=page.getByLabel('Magnet link or info hash');
  await magnet.fill('magnet:?xt=urn:btih:invalid');await click('Open');
  assert.deepEqual(await page.evaluate(()=>swarmCalls),[]);
  await magnet.fill('magnet:?xt=urn:btih:'+'b'.repeat(40)+'&tr=https://ignored.example');
  await click('Open');await page.getByText('Torrent cancelled').waitFor();
  assert.deepEqual(await page.evaluate(()=>swarmCalls),[['begin','b'.repeat(40),0],['stop']]);
  await page.evaluate(()=>window.allowPeers=true);
  await click('Open');await page.locator('.packList').getByText('Pilot.S01E01.webm').click();
  await page.waitForFunction(()=>document.querySelector('video')?.currentTime>0);
  await click('Close');
  await page.locator('.resumeCard').filter({hasText:'Pilot.S01E01'}).first().click();
  await page.waitForFunction(()=>document.querySelector('video')?.currentTime>0);
  assert.deepEqual(await page.evaluate(()=>swarmCalls.slice(-2)),[['begin','b'.repeat(40),0],['select',2]]);
  assert.equal(await page.locator('.peerStats').textContent(),'');
  await click('More');await page.getByText('Buffer statistics').click();await click('Done');
  await page.getByText(/6 peers/).waitFor();
  await click('Files');await click('Season 2');await page.getByText('Finale.S02E03.webm').click();
  await click('Cancel');await page.getByText(/Now playing/).waitFor();
  await click('Season 2');await page.getByText('Finale.S02E03.webm').click();await click('Stop and switch');
  await page.waitForFunction(()=>document.querySelector('video')?.currentTime>0);
  assert.deepEqual(await page.evaluate(()=>swarmCalls.slice(-3)),[['stop'],['begin','b'.repeat(40),0],['select',5]]);
  await click('Close');
  const chooser=page.waitForEvent('filechooser');await click('Open .torrent file');
  await (await chooser).setFiles({name:'fixture.torrent',mimeType:'application/x-bittorrent',buffer:Buffer.from('fixture')});
  await click('Cancel');
  assert.deepEqual(await page.evaluate(()=>swarmCalls.slice(-4)),[['select',5],['stop'],['begin','',12],['stop']]);
  await click('Home');await click('Test movie');await click('Sources');await click('Fixture');
  await panel.getByText('Torrent file link').click();
  await panel.getByText('Cancel',{exact:true}).click();
  assert.deepEqual(await page.evaluate(()=>swarmCalls.slice(-2)),[['begin','',12],['stop']]);
  await page.getByText('Torrent fixture').click();
  await page.waitForFunction(()=>document.querySelector('video')?.currentTime>0);
  await click('Close');
  assert.deepEqual(await page.evaluate(()=>swarmCalls.slice(-3)),[['begin','a'.repeat(40),0],['select',5],['stop']]);
  console.log('Mock torrent consent, magnet, file selection, resume, statistics, season switch, provider and shutdown passed');
  await click('Settings');await click('Disable');
  await click('Home');await click('Test movie');await click('Sources');
  await page.getByText('Set up stream add-ons').waitFor();
  assert.deepEqual(errors,[]);
  console.log('Provider consent, refusal, installation, playback and disabling passed with mock bridge');
 }finally{await browser.close()}
})().catch(e=>{console.error(e);process.exitCode=1});