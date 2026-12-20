// Run only against the isolated migration branch. Never use production identities.
import assert from "node:assert/strict";
import pg from "pg";
import {randomUUID} from "node:crypto";
import app from "./index.mjs";
const url=process.env.DATABASE_URL;
assert(process.env.CIELATA_TEST_HOST && new URL(url).hostname===process.env.CIELATA_TEST_HOST);
const db=new pg.Client({connectionString:url});
const ids=[randomUUID(),randomUUID()];
await db.connect();
try{
 for(const id of ids)await db.query('INSERT INTO neon_auth."user"(id,name,email,"emailVerified") VALUES($1,$2,$3,false)',[id,"Discussion test",id+"@example.com"]);
 let user=ids[0];
 globalThis.fetch=async url=>{
   assert(url.endsWith("/get-session"));
   return Response.json({user:{id:user}});
 };
 async function call(action,fields={},status=200){
 const r=await app.request("/discussion",{method:"POST",headers:{Authorization:"Bearer synthetic-session","Content-Type":"application/json"},body:JSON.stringify({media:"tt123",channel:"chat",seconds:35,action,...fields})});
 assert.equal(r.status,status);return (await r.json()).posts;
 }
 assert.equal((await app.request("/discussion",{method:"POST"})).status,401);
 assert.equal((await app.request("/timings",{method:"POST"})).status,401);
 const timing=async(action,fields={},status=200)=>{
   const r=await app.request("/timings",{method:"POST",headers:{Authorization:"Bearer synthetic-session","Content-Type":"application/json"},body:JSON.stringify({media:"tt123:7:3",runtime:1999,kind:"intro",start:3,end:85,action,...fields})});
   assert.equal(r.status,status);return (await r.json()).segments;
 };
 await timing("submit",{end:2},400);
 await timing("submit",{end:1999},400);
 assert.equal((await timing("submit"))[0].votes,1);
 assert.equal((await timing("submit"))[0].votes,1);
 user=ids[1];
 assert.equal((await timing("list",{runtime:1998})).length,0);
 assert.equal((await timing("list",{media:"tt123:7:4"})).length,0);
 assert.equal((await timing("remove"))[0].votes,1);
 assert.equal((await timing("submit"))[0].votes,2);
 assert.equal((await timing("submit",{kind:"outro",start:1900,end:1999})).length,2);
 user=ids[0];
 const code=randomUUID().replaceAll("-","");
 const room=async(action,extra={},status=200)=>{
   const r=await app.request("/room",{method:"POST",headers:{Authorization:"Bearer synthetic-session","Content-Type":"application/json"},body:JSON.stringify({code,name:"Viewer",action,...extra})});
   assert.equal(r.status,status);return r.json();
 };
 await room("create",{title:{id:"tt123",kind:"movie",episode:"",name:"Film"}});
 await room("tick",{clock:{ready:true,playing:false,pos:18}});
 user=ids[1];
 const guest=await room("tick",{text:"Hello",clock:{pos:99}});
 assert.equal(guest.clock.pos,18);assert.equal(Object.keys(guest.people).length,2);
 user=ids[0];assert.equal((await room("tick")).chat[0][1],"Hello");
 await room("leave");await room("tick",{},404);
 const handles=ids.map(id=>"test_"+id.slice(0,8));
 const member=async(action,handle,extra={},status=200)=>{
   const r=await app.request("/community",{method:"POST",headers:{Authorization:"Bearer synthetic-session","Content-Type":"application/json"},body:JSON.stringify({action,handle,...extra})});
   assert.equal(r.status,status);return r.json();
 };
 await member("register",handles[0]);
 await member("share","",{media:"tt123",title:"film",kind:"movie",collection:"Picks"});
 user=ids[1];await member("register",handles[1]);
 assert.equal((await member("follow",handles[0])).picks.length,0);
 await member("send",handles[0],{body:"test"},400);
 user=ids[0];await member("follow",handles[1]);
 await member("send",handles[1],{body:"test"});
 user=ids[1];const result=await member("vote",handles[0],{media:"tt123"});
 assert.equal(result.picks[0].votes,1);assert.equal(result.messages[0].body,"test");
 user=ids[0];
 const snapshot={titles:[{id:"tt123",type:"movie",name:"Film"}],saved:[],watched:[],progress:{tt123:{at:15,length:300,updated:1,finished:false}}};
 const headers={Authorization:"Bearer synthetic-session","Content-Type":"application/json"};
 assert.equal((await app.request("/",{method:"PUT",headers,body:JSON.stringify({revision:0,snapshot})})).status,200);
 assert.equal((await (await app.request("/",{headers})).json()).snapshot.progress.tt123.at,15);
 const [post]=await call("post",{body:"Test"});
 assert(post.mine);
 await call("post",{body:"Duplicate"},429);
 assert.equal((await call("list",{seconds:30})).length,0);
 user=ids[1];
 assert.equal((await call("delete",{id:post.id})).length,1);
 assert.equal((await call("like",{id:post.id}))[0].likes,1);
 assert.equal((await call("report",{id:post.id})).length,0);
 assert.equal((await call("post",{channel:"reviews",score:9,body:"Test review"}))[0].score,9);
 user=ids[0];
 assert.equal((await call("delete",{id:post.id})).length,0);
 await call("post",{channel:"reviews",score:12,body:"invalid"},400);
 console.log("Discussion isolation, timestamps, ownership, reports, likes and reviews passed");
}finally{
 await db.query('DELETE FROM neon_auth."user" WHERE id=ANY($1::uuid[]) AND name=$2',[ids,"Discussion test"]);
 await db.end();
}
