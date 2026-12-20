import { Hono } from "hono";
import { bodyLimit } from "hono/body-limit";
import { attachDatabasePool } from "@neon/functions";
import pg from "pg";
import {guarded} from "./guard.mjs";
const writes = new Hono();

const pool = new pg.Pool({ connectionString: process.env.DATABASE_URL, max: 4, connectionTimeoutMillis: 5000, allowExitOnIdle:true });
pool.on("error",()=>console.error("Idle database connection lost"));
attachDatabasePool(pool);
const auth = process.env.CIELATA_AUTH_URL;
const app = new Hono({strict:false});
app.onError(() => Response.json({ error: "Service unavailable" }, {status:503}));

app.use("*", async (c, next) => {
  c.header("Cache-Control", "no-store");
  const token = c.req.header("Authorization")?.match(/^Bearer ([A-Za-z0-9%._~+=/-]{10,4096})$/)?.[1];
  if (!token) return c.json({error:"Sign in required"},401);
  if (!auth?.startsWith("https://")) return c.json({error:"Authentication unavailable"},503);
  const session = await fetch(auth+"/get-session", {
    headers: { cookie: "__Secure-neon-auth.session_token="+token },
    redirect:"error", signal:AbortSignal.timeout(7000)
  });
  if(!session.ok) return c.json({error:"Session unavailable"},session.status>=500?503:401);
  const user=(await session.json())?.user;
  if(!user?.id) return c.json({error:"Invalid session"},401);
  c.set("owner",user.id);
  await next();
});

app.get("/",async c=>{
  const {rows}=await pool.query("SELECT revision::int, snapshot FROM cielata.library WHERE user_id=$1",[c.get("owner")]);
  return c.json(rows[0]??{revision:0,snapshot:{titles:[],saved:[],watched:[]}});
});

function snapshot(value){
  if(!value||!["titles","saved","watched"].every(k=>Array.isArray(value[k]) && value[k].length<=20000)) return;
  const titles=new Map();
  for (const v of value.titles){
    if(typeof v?.id!=="string"||!/^tt[0-9]{1,12}$/.test(v.id)||!["movie","series"].includes(v.type)||typeof v.name!=="string"||v.name.length>500) return;
    titles.set(v.id,{id:v.id,type:v.type,name:v.name});
  }
  if(value.saved.some(id=>!titles.has(id))) return;
  if(value.watched.some(id=>typeof id!=="string"||!/^tt[0-9]{1,12}(?::[0-9]{1,6}:[0-9]{1,6})?$/.test(id)||!titles.has(id.split(":")[0])))return;
  const progress={};
  for(const [id,p] of Object.entries(value.progress??{})){
    if(!/^tt[0-9]{1,12}(?::[0-9]{1,6}:[0-9]{1,6})?$/.test(id)||!titles.has(id.split(":")[0])||
       !p||![p.at,p.length,p.updated].every(n=>Number.isSafeInteger(n)&&n>=0)||p.at>p.length||p.length>604800||typeof p.finished!=="boolean")return;
    progress[id]={at:p.at,length:p.length,updated:p.updated,finished:p.finished};
  }
  return {titles:[...titles.values()],saved:[...new Set(value.saved)],watched:[...new Set(value.watched)],progress};
}

writes.put("/",bodyLimit({maxSize:2*1024*1024}),guarded(pool,"/",async (c,pool,body)=>{
  const data=snapshot(body?.snapshot);
  if(!data||!Number.isSafeInteger(body.revision)||body.revision<0)return c.json({error:"Invalid library"},400);
  const args=[c.get("owner"),JSON.stringify(data)];
  const result=body.revision===0
    ?await pool.query("INSERT INTO cielata.library(user_id,snapshot) VALUES ($1,$2) ON CONFLICT DO NOTHING RETURNING revision::int",args)
    :await pool.query("UPDATE cielata.library SET snapshot=$2,revision=revision+1,updated_at=now() WHERE user_id=$1 AND revision=$3 RETURNING revision::int",[...args,body.revision]);
  if(!result.rowCount)return c.json({error:"Library changed on another device"},409);
  return c.json(result.rows[0]);
 }));
writes.post("/timings",bodyLimit({maxSize:2048}),guarded(pool,"/timings",async (c,pool,b)=>{
  const invalid=()=>c.json({error:"Invalid segment"},400);
  if(typeof b?.media!=="string" || !/^tt\d{1,12}(:\d{1,6}:\d{1,6})?$/.test(b.media)
    || !Number.isInteger(b.runtime)||b.runtime<2||b.runtime>604800)return invalid();
  const key=[b.media,b.runtime], owner=c.get("owner");
  if(b.action==="submit"){
    if(!["intro","outro"].includes(b.kind)||![b.start,b.end].every(Number.isInteger)
       ||b.start<0||b.end<=b.start||b.end>b.runtime||b.end-b.start>=b.runtime
       ||(b.kind==="intro"&&b.end===b.runtime))return invalid();
    const result=await pool.query(`INSERT INTO cielata.skip_timings(media,runtime,kind,author,start_s,end_s)
       SELECT $1,$2,$3,$4::uuid,$5,$6 WHERE
       (SELECT count(*) FROM cielata.skip_timings WHERE author=$4 AND updated_at>now()-interval '1 minute')<20
       ON CONFLICT(media,runtime,kind,author) DO UPDATE SET
       start_s=excluded.start_s,end_s=excluded.end_s,updated_at=now()`,[...key,b.kind,owner,b.start,b.end]);
    if(!result.rowCount)return c.json({error:"Try again later"},429);
  }else if(b.action==="remove" && ["intro","outro"].includes(b.kind)){
    await pool.query("DELETE FROM cielata.skip_timings WHERE media=$1 AND runtime=$2 AND kind=$3 AND author=$4",[...key,b.kind,owner]);
  }else if(b.action!=="list")return invalid();
  const {rows}=await pool.query(`SELECT DISTINCT ON (kind) kind,start_s AS start,end_s AS end,count(*)::int AS votes
    FROM cielata.skip_timings WHERE media=$1 AND runtime=$2
    GROUP BY kind,start_s,end_s ORDER BY kind,count(*) DESC,max(updated_at) DESC,start_s,end_s`,key);
  return c.json({segments:rows});
}));

writes.post("/discussion",bodyLimit({maxSize:16384}),guarded(pool,"/discussion",async (c,pool,b)=>{
  const invalid=()=>c.json({error:"Invalid discussion request"},400);
  if(!b || typeof b.media!=="string" || !/^tt\d{1,12}(:\d{1,6}:\d{1,6})?$/.test(b.media)
      || !["comments","reviews","chat"].includes(b.channel))return invalid();
  const key=[c.get("owner"),b.media,b.channel];
  const chat=b.channel==="chat";
  if(chat && (!Number.isInteger(b.seconds)||b.seconds<0||b.seconds>604800))return invalid();
  if(b.action==="post"){
    if(typeof b.body!=="string"||!b.body.trim()||b.body.includes("\0")||b.body.length>1500)return invalid();
    const review=b.channel==="reviews";
    if(review&&(!Number.isInteger(b.score)||b.score<1||b.score>10))return invalid();
    const client=pool;
      const result=await client.query(`INSERT INTO cielata.posts(author,media,channel,body,score,seconds)
        SELECT $1::uuid,$2,$3,$4,$5,$6 WHERE NOT EXISTS
        (SELECT FROM cielata.posts WHERE author=$1 AND created>now()-interval '2 seconds')
        ON CONFLICT (author,media) WHERE channel='reviews'
        DO UPDATE SET body=excluded.body,score=excluded.score,created=now()`,
        [...key,b.body.trim(),review?b.score:null,chat?b.seconds:null]);

      if(!result.rowCount)return c.json({error:"Slow down"},429);

  }else if(b.action!=="list"){
    if(typeof b.id!=="string"||!/^\d{1,18}$/.test(b.id))return invalid();
    const scope="media=$2 AND channel=$3 AND id=$4";
    if(b.action==="delete"){
      await pool.query("DELETE FROM cielata.posts WHERE author=$1 AND "+scope,[...key,b.id]);
    }else if(b.action==="unlike"){
      await pool.query("DELETE FROM cielata.reactions WHERE viewer=$1 AND action='like' AND post IN (SELECT id FROM cielata.posts WHERE "+scope+")",[...key,b.id]);
    }else if(["like","report"].includes(b.action)){
      await pool.query("INSERT INTO cielata.reactions SELECT id,$1::uuid,$5 FROM cielata.posts WHERE "+scope+" AND author<>$1 ON CONFLICT DO NOTHING",[...key,b.id,b.action]);
    }else return invalid();
  }
  const {rows}=await pool.query(`SELECT p.id,p.body,p.score,p.seconds,p.created,p.author=$1 AS mine,
    left(md5(p.author::text||p.media),8) AS handle,
    (SELECT count(*)::int FROM cielata.reactions WHERE post=p.id AND action='like') AS likes,
    EXISTS(SELECT FROM cielata.reactions WHERE post=p.id AND viewer=$1 AND action='like') AS liked
    FROM cielata.posts p WHERE media=$2 AND channel=$3 AND (seconds IS NULL OR seconds<=$4)
    AND NOT EXISTS(SELECT FROM cielata.reactions WHERE post=p.id AND viewer=$1 AND action='report')
    ORDER BY seconds DESC,created DESC,id DESC LIMIT 60`,[...key,chat?b.seconds:0]);
  return c.json({posts:rows});
 }));
writes.post("/room",bodyLimit({maxSize:4096}),guarded(pool,"/room",async (c,pool,b)=>{
  const uid=c.get("owner");
  const invalid=()=>c.json({error:"Invalid room request"},400);
  if(typeof b?.code!=="string"||!/^([a-f0-9]{32})$/.test(b.code))return invalid();
  const name=typeof b.name==="string"?b.name.trim().slice(0,24):"";
  if(!name)return invalid();
  const db=pool;
    if(b.action==="create"){
      const t=b.title;
      if(!t||typeof t.id!=="string"||!["movie","series"].includes(t.kind)||!/^tt\d{1,12}$/.test(t.id)||
        typeof t.name!=="string"||typeof t.episode!=="string"||
        (t.kind==="series"?!t.episode.startsWith(t.id+":")||!/^tt\d+:\d+:\d+$/.test(t.episode):t.episode!==""))return invalid();
      await db.query("DELETE FROM cielata.rooms WHERE host=$1 OR heartbeat<now()-interval '2 minutes'",[uid]);
      const state={title:{id:t.id,episode:t.episode,name:t.name.slice(0,120),kind:t.kind},members:{},chat:[],clock:{pos:0,ready:false,playing:false}};
      await db.query("INSERT INTO cielata.rooms(code,host,state) VALUES($1,$2,$3)",[b.code,uid,state]);
    }
    const {rows:[room]}=await db.query("SELECT host,state,extract(epoch from (clock_timestamp()-heartbeat))::float AS age FROM cielata.rooms WHERE code=$1 AND heartbeat>now()-interval '2 minutes' FOR UPDATE",[b.code]);
    if(!room)return c.json({error:"Room expired"},404);
    const host=room.host===uid,s=room.state;
    if(b.action==="leave"&&host){
      await db.query("DELETE FROM cielata.rooms WHERE code=$1",[b.code]);
      return c.json({});
    }
    const now=Date.now();
    for(const [id,m] of Object.entries(s.members))if(id!==room.host&&now-m.time>20000)delete s.members[id];
    if(b.action!=="replay"){
    if(!s.members[uid]&&Object.keys(s.members).length>=8)return c.json({error:"Room full"},409);
    if(b.action==="leave")delete s.members[uid];
    else{
      const slots=new Set(Object.values(s.members).map(m=>m.slot));
      let slot=host?0:s.members[uid]?.slot;
      if(slot==null){slot=1;while(slots.has(slot))slot++;}
      s.members[uid]={name,time:now,slot,buffering:b.buffering===true};
      if(host)s.waiting=b.waiting===true;
      if(host&&b.clock&&Number.isFinite(b.clock.pos)&&b.clock.pos>=0&&b.clock.pos<604800){
        s.clock={pos:b.clock.pos,ready:b.clock.ready===true,playing:b.clock.playing===true};
      }
      if(typeof b.text==="string"&&b.text.trim()){
        s.chat.push([name,b.text.trim().slice(0,300)]);
        s.chat=s.chat.slice(-40);
      }
    }
    await db.query("UPDATE cielata.rooms SET state=$1,heartbeat=CASE WHEN host=$2 THEN clock_timestamp() ELSE heartbeat END WHERE code=$3",[s,uid,b.code]);

    }
    const people={},buffering={};
    for(const [i,[id,m]] of Object.entries(s.members).entries()){
      const slot=id===room.host?0:(m.slot??(10+i));
      people[slot]=m.name;
      buffering[slot]=m.buffering===true && now-m.time<5000;
    }
    if(!host&&room.age>5)s.clock.playing=false;
    if(!host&&s.clock.playing)s.clock.pos+=Math.max(0,room.age);
    return c.json({title:s.title,clock:s.clock,chat:s.chat,people,buffering,waiting:s.waiting===true});

 }));
writes.post("/community",bodyLimit({maxSize:8192}),guarded(pool,"/community",async (c,pool,b)=>{
 const bad=()=>c.json({error:"Invalid community request"},400);
 if(["vote","remove","share"].includes(b.action) && (typeof b.media!=="string" || !/^tt\d{1,12}$/.test(b.media)))return bad();
 if(b.action==="vote" && b.voted!==undefined && typeof b.voted!=="boolean")return bad();
 if(b.handle!=null && typeof b.handle!=="string")return bad();
 const handle=typeof b.handle==="string"?b.handle.trim().toLowerCase():"";
 const uid=c.get("owner");
 if(b.action==="register"){
   if(!/^[a-z0-9_]{3,24}$/.test(handle))return bad();
   const result=await pool.query("INSERT INTO cielata.members VALUES($1,$2) ON CONFLICT DO NOTHING",[uid,handle]);
   if(!result.rowCount)return c.json({error:"Handle unavailable"},409);
 }
 const me=(await pool.query("SELECT handle FROM cielata.members WHERE uid=$1",[uid])).rows[0];
 if(!me)return c.json({handle:null});
 if(b.action==="presence"){
   if(b.activity===null)await pool.query("DELETE FROM cielata.presence WHERE member=$1",[uid]);
   else {
     if(typeof b.activity!=="string"||!b.activity.trim()||[...b.activity].length>160||/[\x00-\x1F\x7F]/u.test(b.activity))return bad();
     await pool.query(`INSERT INTO cielata.presence(member,activity) VALUES($1,$2)
      ON CONFLICT(member) DO UPDATE SET activity=excluded.activity,updated_at=now()`,[uid,b.activity]);
   }
   await pool.query("DELETE FROM cielata.presence WHERE updated_at<now()-interval '75 seconds'");
   return c.json({presence:true});
 }
 const other=handle&&handle!==me.handle?(await pool.query("SELECT uid FROM cielata.members WHERE handle=$1",[handle])).rows[0]?.uid:null;
 if(handle&&handle!==me.handle&&!other)return c.json({error:"No such member"},404);
 if(other&&b.action==="follow")await pool.query("INSERT INTO cielata.follows VALUES($1,$2) ON CONFLICT DO NOTHING",[uid,other]);
 if(other&&b.action==="unfollow")await pool.query("DELETE FROM cielata.follows WHERE src=$1 AND dst=$2",[uid,other]);
 const people=(await pool.query(`SELECT handle, EXISTS(SELECT FROM cielata.follows WHERE src=$1 AND dst=m.uid) AS following,
    EXISTS(SELECT FROM cielata.follows WHERE src=m.uid AND dst=$1) AS follower,
    (SELECT activity FROM cielata.presence p
      JOIN cielata.follows a ON a.src=$1 AND a.dst=p.member
      JOIN cielata.follows z ON z.src=p.member AND z.dst=$1
      WHERE p.member=m.uid AND p.updated_at>now()-interval '75 seconds') AS activity
    FROM cielata.members m WHERE uid IN(SELECT src FROM cielata.follows WHERE dst=$1 UNION SELECT dst FROM cielata.follows WHERE src=$1) ORDER BY handle`,[uid])).rows;
 const friend=people.some(p=>p.handle===handle&&p.follower&&p.following);
 if(b.action==="send"){
   if(!friend||typeof b.body!=="string"||!b.body.trim()||b.body.length>600||b.body.includes("\0"))return bad();
   await pool.query("INSERT INTO cielata.messages(src,dst,body) VALUES($1,$2,$3)",[uid,other,b.body.trim()]);
 }
 if(b.action==="share"){
   if(!/^tt\d{1,12}$/.test(b.media)||!["movie","series"].includes(b.kind)||typeof b.title!=="string"||!b.title.trim()||typeof b.collection!=="string")return bad();
   await pool.query(`INSERT INTO cielata.picks VALUES($1,$2,$3,$4,$5,$6)
     ON CONFLICT(owner,media) DO UPDATE SET collection=excluded.collection,public=excluded.public`,
     [uid,b.media,b.kind,b.title.slice(0,200),b.collection.trim().slice(0,60)||"Watchlist",b.public===true]);
 }
 if(b.action==="remove")await pool.query("DELETE FROM cielata.picks WHERE owner=$1 AND media=$2",[uid,b.media]);
 if(b.action==="vote"){
   const r=b.voted===false?null:await pool.query("INSERT INTO cielata.votes SELECT owner,media,$1 FROM cielata.picks WHERE owner=$2 AND media=$3 AND (public OR $4 OR owner=$1) ON CONFLICT DO NOTHING",[uid,other||uid,b.media,friend]);
   if(b.voted===false || (b.voted===undefined && !r.rowCount))await pool.query("DELETE FROM cielata.votes WHERE owner=$1 AND media=$2 AND voter=$3",[other||uid,b.media,uid]);
 }
 const picks=(await pool.query(`SELECT m.handle,p.media AS id,p.kind AS type,p.title AS name,p.collection,p.public,p.owner=$1 AS mine,
   (SELECT count(*)::int FROM cielata.votes v WHERE v.owner=p.owner AND v.media=p.media) AS votes,
   EXISTS(SELECT FROM cielata.votes v WHERE v.owner=p.owner AND v.media=p.media AND voter=$1) AS voted
   FROM cielata.picks p JOIN cielata.members m ON m.uid=p.owner WHERE
   CASE WHEN $4 THEN public ELSE owner=$2 AND (public OR $3 OR owner=$1) END
   ORDER BY votes DESC,collection,title LIMIT 100`,[uid,other||uid,friend,b.discover===true])).rows;
 const messages=friend?(await pool.query(`SELECT body,src=$1 AS mine,created FROM cielata.messages
 WHERE (src=$1 AND dst=$2) OR (src=$2 AND dst=$1) ORDER BY id DESC LIMIT 60`,[uid,other])).rows.reverse():[];
 return c.json({handle:me.handle,people,messages,picks,friend});
}));
app.route("/retry",writes);
app.route("/",writes);
export default app;
