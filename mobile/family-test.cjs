const {chromium}=require('playwright');
const assert=require('node:assert/strict');
const path=require('node:path');
const base='https://app.cielata.invalid/';
(async()=>{
 const browser=await chromium.launch();
 try{
  const page=await browser.newPage({viewport:{width:360,height:780},isMobile:true,hasTouch:true});
  page.setDefaultTimeout(5000);
  const errors=[],requests=[];
  page.on('pageerror',e=>errors.push(e.message));
  await page.addInitScript(()=>{window.CielataProviders={reset(){},release(){},download(){}}});
  const movie={id:'tt2',name:'Sample',type:'movie'};
  await page.route('**/*',r=>{
   const url=r.request().url();
   if(/offline\/sample[123]\.webm$/.test(url))return r.fulfill({path:path.join(__dirname,'../target/mobile/fixture.webm')});
   if(url.startsWith(base)){
    const f=url.slice(base.length);
    return r.fulfill({path:path.join(__dirname,f==='offline/sample.webm'?'../target/mobile/fixture.webm':f==='cielata.png'?'../assets/cielata.png':'web/'+f)});
   }
   requests.push(url);
   return r.fulfill({headers:{'access-control-allow-origin':'*'},json:{meta:movie,metas:url.includes('/series/')?[]:[movie]}});
  });
  const click=name=>page.getByRole('button',{name,exact:true}).click();
  const text=t=>page.getByText(t,{exact:true});
  const fill=(field,val)=>page.getByPlaceholder(field,{exact:true}).fill(val);
  const unlock=async()=>{await text('Viewer').click();await fill('Current PIN','6138');await click('Unlock');await text('Sample').first().waitFor()};
  const child=async()=>{
    await click('Switch profile');await text('Junior').click();
    await text('Junior’s picks').waitFor();
    assert.ok(await page.locator('nav').isHidden());
    assert.equal(await page.locator('input').count(),0);
    await text('Sample').click();
  };
  await page.goto(base+'index.html');
      await page.getByText('Agree and continue',{exact:true}).click();
      await page.waitForSelector('#viewer');
  await click('Enable Cinemeta');await click('Settings');await click('Set PIN');
  await fill('New PIN','6138');await fill('Confirm PIN','1111');await click('Set PIN');
  await text('The PINs do not match.').waitFor();
  await fill('Confirm PIN','6138');await click('Set PIN');await text('Change PIN').waitFor();
  assert.ok(!JSON.stringify(await page.evaluate(()=>JSON.parse(localStorage.profiles)[0].pin)).includes('"6138"'));
  await page.evaluate(m=>localStorage.downloads=JSON.stringify([{name:'sample.webm',m,v:null}]),movie);
  await page.reload();await text('Viewer').click();
  for(let i=0;i<5;i++){
    await fill('Current PIN','9999');await click('Unlock');
    await page.waitForFunction(n=>JSON.parse(localStorage.getItem('pinDelay.default')||'{}').count===n,i+1);
  }
  await page.reload();await text('Viewer').click();await fill('Current PIN','6138');await click('Unlock');
  await page.getByText(/Try again in/).waitFor();
  await page.evaluate(()=>localStorage.removeItem('pinDelay.default'));await click('Cancel');
  await unlock();await click('Settings');await fill('Child’s name','Junior');await click('Add child');
  await text('Remove child').waitFor();assert.equal(await text('Remove PIN').count(),0);
  await click('Home');await text('Sample').first().click();await click('Approve for Kids');
  await text('Remove from Kids').waitFor();
  const before=requests.length;
  await child();await text('Ask an adult to share a download from Library.').waitFor();
  assert.equal(requests.length,before);
  await click('Switch profile');await unlock();await click('Library');
  await page.getByRole('switch',{name:'Share download with kids'}).check();
  await child();await click('Play · Sample');await page.locator('video').waitFor();
  await click('Close');await click('Switch profile');await unlock();
  await text('Sample').first().click();await click('Remove from Kids');await click('Approve for Kids');
  await child();await text('Ask an adult to share a download from Library.').waitFor();
  await click('Switch profile');await unlock();
  await page.evaluate(m=>{
    localStorage.downloads=JSON.stringify([1,3,2].map(n=>({name:'sample'+n+'.webm',m,v:{season:1,episode:n,title:'Part '+n},shared:n===1})));
  },movie);
  await child();await click('Play · S1 · E1 Part 1');
  await click('More');assert.equal(await text('Play next episode').count(),0);
  await click('Done');await click('Close');await click('Switch profile');await unlock();
  await click('Library');
  const open=()=>click('Sample · S1 E1');
  const end=async()=>{
    await page.waitForFunction(()=>document.querySelector('video')?.currentTime>0);
    await page.locator('video').evaluate(v=>v.playbackRate=16);
    await text('Play next').waitFor().catch(async e=>{
      console.log(errors,await page.locator('video').evaluate(v=>[v.src,v.currentTime,v.ended,v.duration,v.paused,v.seekable.length,v.parentElement.innerText]));throw e;
    });
  };
  await open();await end();await text('Up next').waitFor();
  await click('Dismiss');await click('More');
  await page.getByText('Autoplay next download').click();
  await click('Play next episode');
  await page.waitForFunction(()=>document.querySelector('video').src.endsWith('sample2.webm'));
  await end();await click('Dismiss');
  await click('Close');await open();await end();
  await page.waitForFunction(()=>document.querySelector('video').src.endsWith('sample2.webm'),null,{timeout:12000});
  await click('Close');
  await page.evaluate(()=>localStorage.downloads=JSON.stringify(JSON.parse(localStorage.downloads).filter(x=>x.v.episode!==2)));
  await click('Library');await open();await click('More');
  assert.equal(await text('Play next episode').count(),0);
  console.log('Next download, child restrictions, dismiss and autoplay passed');
  assert.deepEqual(errors,[]);console.log('Household PIN, cooldown, sharing and revocation passed');
 }finally{await browser.close()}
})().catch(e=>{console.error(e);process.exitCode=1});