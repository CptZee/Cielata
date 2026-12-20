import assert from "node:assert/strict";
import {Hono} from "hono";
import {analytics} from "./analytics.mjs";

const app = new Hono();
const calls = [];
analytics(app,{async query(sql,args){
  calls.push(args);
  return {rows:[{label:"Dec 20",desktop:"4",ios:"1",android:"2"}]};
}});
delete process.env.CIELATA_ANALYTICS_PASSWORD;
assert.equal((await app.request("/analytics")).status,404);
const secret = process.env.CIELATA_ANALYTICS_PASSWORD = crypto.randomUUID();
assert.equal((await app.request("/analytics")).status,401);
const post = (name,body)=>app.request("/analytics/v2/"+name,{method:"POST",body});
assert.equal((await post("unknown")).status,400);
assert.equal((await post("desktop","extra")).status,400);
assert.equal((await post("ios","0")).status,200);
assert.deepEqual(calls,[["ios",Math.floor(Date.now()/86400000),0]]);
const result = await app.request("/analytics",{headers:{Authorization:"Basic "+Buffer.from("admin:"+secret).toString("base64")}});
assert.equal(result.status,200);
assert.match(await result.text(),/Today<b>7/);
