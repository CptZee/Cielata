
import pg from "pg";
import assert from "node:assert/strict";
import {randomUUID} from "node:crypto";
import {readFile} from "node:fs/promises";
import app from "./index.mjs";
const connectionString=process.env.DATABASE_URL;
assert(process.env.CIELATA_TEST_HOST && new URL(connectionString).hostname===process.env.CIELATA_TEST_HOST);
const db=new pg.Client({connectionString});
const ids=[randomUUID(),randomUUID()];
const names=ids.map(id=>"check"+id.slice(0,8));
await db.connect();
try {
 const sql=await readFile(new URL("./schema.sql",import.meta.url),"utf8");
 await db.query(sql.slice(sql.indexOf("CREATE TABLE IF NOT EXISTS cielata.presence"),sql.lastIndexOf("COMMIT;")));
 for(const id of ids)await db.query('INSERT INTO neon_auth."user"(id,name,email,"emailVerified") VALUES($1,$2,$3,false)',[id,"Presence test",id+"@example.com"]);
 let user;
 globalThis.fetch=async url=>{assert(url.endsWith("/get-session"));return Response.json({user:{id:user}})};
 async function call(i,action,extra={},status=200){
 user=ids[i];
 const r=await app.request("/community",{method:"POST",headers:{Authorization:"Bearer synthetic-session","Content-Type":"application/json"},body:JSON.stringify({action,...extra})});
 assert.equal(r.status,status);return r.json();
 }
 assert.equal((await app.request("/community",{method:"POST"})).status,401);
 for(const i of [0,1])await call(i,"register",{handle:names[i]});
 await call(0,"presence",{activity:"x".repeat(161)},400);
 await call(0,"presence",{activity:"Watching · Test"});
 const read=async()=> (await call(1,"list")).people.find(p=>p.handle===names[0])?.activity;
 await call(1,"follow",{handle:names[0]});
 assert.equal(await read(),null);
 await call(0,"follow",{handle:names[1]});
 assert.equal(await read(),"Watching · Test");
 await db.query("UPDATE cielata.presence SET updated_at=now()-interval '80 seconds' WHERE member=$1",[ids[0]]);
 assert.equal(await read(),null);
 await call(0,"presence",{activity:"Online"});
 await call(0,"presence",{activity:null});
 assert.equal(await read(),null);
 await call(0,"presence",{activity:"Online"});
 await call(1,"unfollow",{handle:names[0]});
 assert.equal(await read(),null);
 console.log("Presence access, input limits, expiry, withdrawal and unfollow passed");
}finally{
 await db.query('DELETE FROM neon_auth."user" WHERE id=ANY($1::uuid[])',[ids]);
 await db.end();
}