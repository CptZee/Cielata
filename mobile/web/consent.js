'use strict';
(() => {
  const key = 'analytics-v2';
  const panel = document.querySelector('main');
  const notice = 'Help measure usage? If enabled, each launch sends the platform and previous reporting day (or first report), even in private mode. We keep daily totals for 730 days and a lifetime total while the service runs. No account ID, device ID or viewing history is sent. The host receives your IP. You can change this choice in settings.';
  const enabled = () => localStorage.getItem(key)==='yes';
  window.analyticsSettings = container => {
    const toggle = document.createElement('button');
    toggle.textContent = enabled() ? 'Turn off usage analytics' : 'Review optional analytics';
    toggle.onclick = () => {
      if(enabled()) {
        localStorage.setItem(key,'no');
        toggle.textContent='Review optional analytics';
      } else {
        localStorage.removeItem(key);
        location.reload();
      }
    };
    container.append(toggle);
  };
  function start() {
    panel.replaceChildren();
    if(enabled()){
      const platform = location.protocol === 'file:' ? 'ios' : 'android';
      const last = localStorage.getItem('analytics-last-day') || '0';
      if(/^[0-9]{1,6}$/.test(last)) fetch('https://br-little-recipe-bi34ixv0-metrics.compute.c-5.ap-southeast-1.aws.neon.tech/analytics/v2/'+platform,
        {method:'POST',body:last,credentials:'omit',redirect:'error'})
        .then(r=>r.ok?r.text():'').then(day=>{
          if(/^[0-9]{1,6}$/.test(day)) localStorage.setItem('analytics-last-day',day);
        }).catch(()=>{});
    }
    for (const name of ['hub','account','discovery','sources','library','player','app']) {
      const script = document.createElement('script');
      script.async = false;
      script.src = name+'.js';
      document.head.append(script);
    }
  }
  if (localStorage.getItem(key)) return start();
  function add(tag,text) {
    const node=document.createElement(tag);
    node.textContent=text;
    panel.append(node);
    return node;
  }
  add('h1','Optional usage analytics');
  add('p',notice);
  const agree=add('button','Agree and continue');
  const decline=add('button','Decline');
  function choose(value) {
    try { localStorage.setItem(key,value); } catch {}
    start();
  }
  agree.onclick=()=>choose('yes');
  decline.onclick=()=>choose('no');
})();
