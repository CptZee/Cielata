const {chromium}=require('playwright');
const assert=require('node:assert/strict');
const path=require('node:path');
const base='https://app.cielata.invalid/';
(async()=>{
  const browser=await chromium.launch({headless:true});
  try{
    for(const width of [320,390,768]){
      const page=await browser.newPage({viewport:{width,height:812},isMobile:true,hasTouch:true});
      const errors=[],queries=[],launches=[];
      page.on('pageerror',e=>errors.push(e.message));
      await page.route('**/*',route=>{
        const url=route.request().url();
        if(url.endsWith("/analytics/v2/android")){
          launches.push(route.request().method());
          return route.fulfill({headers:{"access-control-allow-origin":"*"},body:"20000"});
        }
        if(url.startsWith(base)){
          const file=url.substring(base.length);
          const root=file==='cielata.png'?'../assets':'web';
          return route.fulfill({path:path.join(__dirname,root,file)});
        }
        if(!url.startsWith('https://v3-cinemeta.strem.io/'))return route.abort();
        queries.push(url);
        const series=url.includes('/series/');
        const meta={name:series?'The Test Series':'The Test Movie',id:series?'tt1':'tt2',type:series?'series':'movie',
          description:'A short synopsis.',videos:[{season:1,episode:1,title:'Pilot'},{season:2,episode:1,title:'Return'}]};
        return route.fulfill({headers:{'access-control-allow-origin':'*'},json:{meta,metas:[meta]}});
      });
      page.setDefaultTimeout(4000);
      await page.goto(base+'index.html');
      await page.getByText('Decline',{exact:true}).click();
      await page.waitForSelector('#viewer');
      await page.evaluate(()=>{const div=document.createElement('div');window.analyticsSettings(div);div.firstChild.click()});
      await page.waitForSelector('h1',{state:'attached'});
      await page.getByText('Agree and continue',{exact:true}).waitFor();
      assert.deepEqual(launches,[]);
      await page.getByText('Agree and continue',{exact:true}).click();
      await page.waitForSelector('#viewer');
      assert.deepEqual(launches,['POST']);
      const click=name=>page.getByRole('button',{name,exact:true}).click();
      assert.equal(queries.length,0);
      await click('Enable Cinemeta');
      await click('The Test Series');
      await click('Season 2');
      await page.getByText('1. Return').waitFor();
      await click('+ Save');
      await click('‹ Back');
      await click('Search');
      await page.locator('input').fill('A & B');
      await page.locator('form button').click();
      await page.getByText('The Test Movie').waitFor();
      assert.ok(queries.some(q=>q.endsWith('search=A%20%26%20B.json')));
      await click('Settings');await click('Disable Cinemeta');
      const count=queries.length;
      await click('Turn off usage analytics');
      await page.reload();await click('Library');
      assert.deepEqual(launches,['POST']);await click('The Test Series');
      await click('Remove from library');
      assert.equal(queries.length,count);
      assert.ok(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth));
      assert.deepEqual(errors,[]);
      console.log(width,'passed');await page.close();
    }
  }finally{await browser.close()}
})().catch(e=>{console.error(e);process.exitCode=1});
