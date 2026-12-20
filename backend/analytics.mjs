import {bodyLimit} from "hono/body-limit";
import { timingSafeEqual } from "node:crypto";

export function analytics(app, pool) {
  app.post("/analytics/v2/:platform", bodyLimit({maxSize:8}), async c => {
    const platform = c.req.param("platform");
    const value = await c.req.text();
    if (!["desktop","android","ios"].includes(platform) || !/^(0|[1-9][0-9]{0,5})$/.test(value))
      return c.body(null,400);
    const day = Math.floor(Date.now()/86400000);
    const previous = Number(value);
    if(previous>day) return c.body(null,400);
    await pool.query(`WITH expired AS (
      DELETE FROM cielata.launches WHERE day < date '1970-01-01' + $2::int - 729
    ), old_visits AS (
      DELETE FROM cielata.returns_by_day WHERE day < $2::int - 729
    ), visits AS (
      INSERT INTO cielata.returns_by_day AS v(day,previous,total)
      SELECT $2::int,greatest($3::int,$2::int-730),1 WHERE $3::int < $2::int
      ON CONFLICT(day,previous) DO UPDATE SET total=v.total+1
    ), first_open AS (
      UPDATE cielata.lifetime SET total=total+1 WHERE singleton AND $3::int=0
    ) INSERT INTO cielata.launches AS l(day,platform,total)
      VALUES(date '1970-01-01'+$2::int,$1,1)
      ON CONFLICT(day,platform) DO UPDATE SET total=l.total+1`,[platform,day,previous]);
    c.header("Access-Control-Allow-Origin","*");
    c.header("Cache-Control","no-store");
    return c.text(String(day));
  });
  app.get("/analytics", async (c,next) => {
    c.header("Cache-Control","no-store");
    c.header("Content-Security-Policy","default-src 'none'; style-src 'unsafe-inline'; frame-ancestors 'none'");
    const password = process.env.CIELATA_ANALYTICS_PASSWORD;
    if (!password || password.length < 20) return c.notFound();
    const expected = Buffer.from("Basic "+Buffer.from("admin:"+password).toString("base64"));
    const supplied = Buffer.from(c.req.header("Authorization")??"");
    if(supplied.length!==expected.length || !timingSafeEqual(supplied,expected)){
      c.header("WWW-Authenticate", 'Basic realm="Cielata"');
      return c.text("Sign in required",401);
    }
    return next();
  }, async c => {
    const ranges = {week:7, month:30, quarter:90, year:365, twoYears:730};
    const range = c.req.query("range");
    const days = Object.hasOwn(ranges,range) ? ranges[range] : 30;
    await pool.query("DELETE FROM cielata.launches WHERE day < (now() AT TIME ZONE 'UTC')::date - 729");
    const today = Math.floor(Date.now()/86400000);
    await pool.query("DELETE FROM cielata.returns_by_day WHERE day < $1::int - 729",[today]);
    // Only the first visit in a window has a previous day outside it.
    const {rows:[users]} = await pool.query(`
      SELECT (SELECT total FROM cielata.lifetime) AS lifetime,
        coalesce(sum(total) FILTER (WHERE day >= $1::int-$2::int+1 AND previous <= $1::int-$2::int),0) AS current_users,
        coalesce(sum(total) FILTER (WHERE day >= $1::int-29 AND previous <= $1::int-30),0) AS active,
        coalesce(sum(total) FILTER (WHERE day >= $1::int-6 AND previous <= $1::int-7),0) AS weekly,
        coalesce(sum(total) FILTER (WHERE day=$1::int),0) AS daily
      FROM cielata.returns_by_day`,[today,days]);
    const {rows} = await pool.query(`
      WITH days AS (SELECT (now() AT TIME ZONE 'UTC')::date - generate_series(0,$1::int-1) AS day)
      SELECT to_char(day,'YYYY-MM-DD') AS label,
        coalesce(sum(total) FILTER (WHERE platform='desktop'),0) AS desktop,
        coalesce(sum(total) FILTER (WHERE platform='android'),0) AS android,
        coalesce(sum(total) FILTER (WHERE platform='ios'),0) AS ios
      FROM days LEFT JOIN cielata.launches USING(day) GROUP BY day ORDER BY day DESC`,[days]);
    return c.html(dashboard(rows,users,days,ranges));
  });
}

function dashboard(rows,users,days,ranges) {
  const totals = rows.map(r => +r.desktop + +r.android + +r.ios);
  const peak = Math.max(1,...totals);
  const sum = n => totals.slice(0,n).reduce((a,b)=>a+b,0).toLocaleString("en-US");
  return `<!doctype html><html lang="en"><meta charset="utf-8">
  <meta name="viewport" content="width=device-width,initial-scale=1">
  <title>Cielata · Launches</title><style>
  body{background:#11121b;color:#eeefff;font:15px system-ui;margin:5vh auto;padding:0 4%;max-width:840px}
  header{letter-spacing:.18em;color:#96efce;font-weight:bold}
  section{display:flex;gap:2%}article{background:#202233;border-radius:16px;padding:3%;flex:1}
  b{display:block;font-size:clamp(20px,4vw,38px)}p,th{color:#b1b6cf}
  table{width:100%;text-align:right;border-collapse:collapse;font-variant-numeric:tabular-nums}
  td,th{padding:10px 2px;border-bottom:1px solid #303247}tr>:first-child{text-align:left}
  i{display:block;height:9px;background:#96efce;border-radius:4px}td:last-child{width:32%;padding-left:3%}
  @media(max-width:550px){td:last-child,th:last-child{display:none}body{font-size:13px}}
  a{color:#96efce;display:inline-block;padding:8px}a[aria-current]{background:#333949;border-radius:8px;color:white}
  h1{margin-top:32px}p{line-height:1.55}article{min-width:0;overflow-wrap:anywhere}body{font-variant-numeric:tabular-nums}
  </style><header>CIELATA</header><h1>Users</h1>
  <section><article>Unique · ${days} days<b>${users.current_users}</b></article><article>Lifetime users<b>${users.lifetime}</b></article><article>Active · 30 days<b>${users.active}</b></article></section>
  <p>Active today · ${users.daily} &nbsp; / &nbsp; 7 days · ${users.weekly}</p>
  <p>Estimates for opted-in installations since rollout. Active means opened in the period. Reinstalls, multiple devices or lost confirmations can inflate counts. Offline launches can be missed.</p>
  <h1>App launches</h1>
  <nav>${Object.entries(ranges).map(([key,n])=>`<a href="?range=${key}" ${n===days?'aria-current="page"':''}>${n} days</a>`).join('')}</nav>
  <section><article>Today<b>${sum(1)}</b></article>${days===7?"":"<article>7 days<b>"+sum(7)+"</b></article>"}<article>${days} days<b>${sum(days)}</b></article></section>  <p>UTC · Includes repeat opens and today’s partial counts. Refresh for updates.</p>
  <table><thead><tr><th>Date</th><th>Desktop</th><th>Android</th><th>iOS</th><th>Total</th><th></th></tr></thead>
  <tbody>${rows.map((r,j)=>`<tr><td>${r.label}</td><td>${r.desktop}</td><td>${r.android}</td><td>${r.ios}</td><td>${totals[j]}</td><td><i style="width:${100*totals[j]/peak}%"></i></td></tr>`).join("")}</tbody></table></html>`;
}
