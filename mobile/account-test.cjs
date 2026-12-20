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
    window.CielataProviders={
      authorize(id,url,media){
        const token=media?'video':url.endsWith('manifest.json')?'manifest':'sources';
        window.providerResult(id,window.acceptHost?token:'');
      },
      release(){},reset(){},seal(){return 'encrypted'},open(){return 'https://provider.example/manifest.json'}
    };
  });
  await page.addInitScript(()=>{
    window.log=[];
    window.CielataAccount={
      login(id){serviceReply(id,200,'{}')},logout(){},
      call(id,path,body){
        const data=body?JSON.parse(body):{};
        window.log.push([path,data]);
        if(path==='room')return serviceReply(id,200,JSON.stringify({title:data.title||{name:'Test movie',id:'tt234',kind:'movie'},clock:{},people:{1:'Viewer'},chat:[]}));
        if(path==='discussion')return serviceReply(id,200,JSON.stringify({posts:[]}));
        serviceReply(id,200,JSON.stringify({revision:3,snapshot:{titles:[{id:'tt23',name:'Cloud title',type:'movie'}],watched:[],saved:['tt23']}}));
      }
    };
  });
  await page.route('**/*',route=>{
    const url=route.request().url();
    if(url.startsWith(base+'approved/')){
      calls.push(url);
      if(url.endsWith('video'))return route.fulfill({contentType:'video/webm',path:path.join(__dirname,'../target/mobile/fixture.webm')});
      if(url.endsWith('manifest'))return route.fulfill({json:{name:'Fixture',resources:['stream']}});
      return route.fulfill({json:{streams:[{title:'Sample',url:'https://video.example/sample.webm'},{url:'http://bad.example'}]}});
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
  await click('Sign in');
  assert.equal(await page.evaluate(()=>window.log.length),0);
  await click('Merge library');await click('Agree and merge');
  await page.getByText('Cloud copy updated.').waitFor();
  await click('Library');await page.getByText('Cloud title').waitFor();
  await click('Home');await click('Test movie');
  await click('5 stars');await click('+ Save');await click('Up next');
  await click('Reviews');await page.getByPlaceholder('Write a review…').fill('Great');
  await click('Post review');
  assert.equal(await page.evaluate(()=>window.log.at(-1)[1].score),10);
  await click('Watch party');await click('Start party');
  const link=await page.getByLabel('Private invite').inputValue();
  assert.match(link,/^cielata:\/\/online\/[0-9a-f]{32}$/);
  await click('End party');await page.getByLabel('Invite link').fill(link);
  await click('Join party');await click('Leave party');
  await click('Settings');await click('Sign out');
  await page.getByRole('button',{name:'Sign in',exact:true}).waitFor();
  assert.deepEqual(errors,[]);
  console.log('Mock sign-in, manual sync, ratings, reviews, hosting and joining passed');
 }finally{await browser.close()}
})().catch(e=>{console.error(e);process.exitCode=1});