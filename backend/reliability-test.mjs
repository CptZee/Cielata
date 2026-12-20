
// Run only in an empty, disposable PostgreSQL database on loopback.
import assert from "node:assert/strict";
import {randomUUID,randomBytes} from "node:crypto";
import {readFile} from "node:fs/promises";
import pg from "pg";
const url = new URL(process.env.DATABASE_URL);
assert.equal(url.hostname,"127.0.0.1");
assert.equal(url.search,"");
const db = new pg.Client({connectionString:url.href});
await db.connect();
try {
  await db.query('CREATE SCHEMA neon_auth; CREATE TABLE neon_auth."user"(id uuid primary key,name text,email text,"emailVerified" boolean)');
  const schema = await readFile(new URL("./schema.sql",import.meta.url),"utf8");
  await db.query(schema);
  await db.query(schema);
  const uid=randomUUID();
  await db.query('INSERT INTO neon_auth."user"(id) VALUES($1)',[uid]);
  const {default:app} = await import("./index.mjs");
  globalThis.fetch=async()=>Response.json({user:{id:uid}});
  const key=()=>randomBytes(16).toString("hex");
  async function call(path,body,id=key()){
    const r=await app.request(path,{method:path==="/"||path==="/retry/"?"PUT":"POST",
      headers:{Authorization:"Bearer synthetic-session","Content-Type":"application/json","Idempotency-Key":id},
      body:JSON.stringify(body)});
    return [r.status,await r.json()];
  }
  const upload={revision:0,snapshot:{titles:[],saved:[],watched:[]}};
  const id=key();
  const pair=await Promise.all([call("/",upload,id),call("/",upload,id)]);
  assert.deepEqual(pair,[[200,{revision:1}],[200,{revision:1}]]);
  assert.deepEqual(await call("/retry/",upload,id),pair[0]);
  assert.equal((await call("/",{...upload,revision:1},id))[0],409);
  const race=await Promise.all([1,2].map(()=>call("/",{...upload,revision:1})));
  assert.deepEqual(race.map(r=>r[0]).sort(),[200,409]);
  const post={action:"post",channel:"comments",media:"tt12",body:"A viewer's comment"};
  const results=await Promise.all([call("/discussion",post),call("/discussion",post)]);
  assert.deepEqual(results.map(r=>r[0]),[200,200]);
  assert.equal((await db.query("SELECT * FROM cielata.posts")).rowCount,1);
  assert.equal((await call("/discussion",{...post,media:["tt12"]}))[0],400);
  assert.equal((await call("/community",{action:"register",handle:"tester"}))[0],200);
  const peer=randomUUID();
  await db.query('INSERT INTO neon_auth."user"(id) VALUES($1)',[peer]);
  await db.query("INSERT INTO cielata.members VALUES($1,'friend')",[peer]);
  await db.query("INSERT INTO cielata.follows VALUES($1,$2),($2,$1)",[uid,peer]);
  const direct={action:"send",handle:"friend",body:"Here's my pick"};
  const sent=await Promise.all([call("/community",direct),call("/community",direct)]);
  assert.deepEqual(sent.map(r=>r[0]),[200,200]);
  assert.equal((await db.query("SELECT * FROM cielata.messages")).rowCount,1);
  assert.equal((await call("/community",direct,"short"))[0],400);
  const share={action:"share",kind:"movie",title:"A title",media:"tt12",collection:"Favorites"};
  assert.equal((await call("/community",share))[0],200);
  for(const voted of [true,false]){
    const vote={action:"vote",media:"tt12",voted};
    const responses=await Promise.all([call("/community",vote),call("/community",vote)]);
    assert.deepEqual(responses.map(r=>r[0]),[200,200]);
    assert.equal((await db.query("SELECT * FROM cielata.votes")).rowCount,Number(voted));
  }
  const room={action:"create",name:"Guest",code:key(),title:{name:"Title",kind:"movie",episode:"",id:"tt12"}};
  assert.equal((await call("/room",room))[0],200);
  const chat={...room,action:"tick",text:"Hello"};
  const msg=key();
  await call("/room",chat,msg);
  const replay=await call("/retry/room",chat,msg);
  assert.deepEqual(replay[1].chat,[["Guest","Hello"]]);
  // Fail the last write, after the mutation but before commit.
  await db.query("ALTER TABLE cielata.write_receipts ADD CONSTRAINT test_failure CHECK(false) NOT VALID");
  const remove={action:"remove",media:"tt12"};
  const attempt=key();
  assert.equal((await call("/community",remove,attempt))[0],503);
  assert.equal((await db.query("SELECT * FROM cielata.picks")).rowCount,1);
  await db.query("ALTER TABLE cielata.write_receipts DROP CONSTRAINT test_failure");
  assert.equal((await call("/retry/community",remove,attempt))[0],200);
  assert.equal((await db.query("SELECT * FROM cielata.picks")).rowCount,0);
  await db.query('DELETE FROM neon_auth."user" WHERE id=$1',[uid]);
  assert.equal((await db.query("SELECT * FROM cielata.write_receipts")).rowCount,0);
  console.log("Concurrent writes, replay, validation and rollback passed");
} finally {await db.end()}
