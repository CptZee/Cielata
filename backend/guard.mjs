
import {createHash} from "node:crypto";

const hash = value => createHash("sha256").update(value).digest("hex");
const actions = {
  "/community": ["register","list","follow","unfollow","share","remove","send","vote","presence"],
  "/room": ["create","tick","leave"],
  "/discussion": ["list","post","like","unlike","delete","report"],
  "/timings": ["list","submit","remove"]
};

// The route body limit runs before this wrapper. Never retain request or response text.
export function guarded(pool, route, handle) {
  return async c => {
    const b = await c.req.json().catch(()=>null);
    const key = c.req.header("Idempotency-Key");
    if (!b || typeof b !== "object" || Array.isArray(b) ||
        (route !== "/" && !actions[route].includes(b.action)) ||
        (key !== undefined && !/^[a-f0-9]{32}$/.test(key)) ||
        ((c.req.path === "/retry" || c.req.path.startsWith("/retry/")) && !key))
      return c.json({error:"Invalid request"},400);
    if (route !== "/" && b.action === "list") return handle(c,pool,b);
    const owner = c.get("owner");
    const transient = (route === "/community" && b.action === "presence") || (route === "/room" && b.action === "tick" && !b.text);
    const digest = transient ? null : hash(route+"\n"+JSON.stringify(b));
    const coalesce = route !== "/" && (b.action === "post" || b.action === "send" ||
      (b.action === "vote" && b.voted === undefined) || b.action === "create");
    const db = await pool.connect();
    let discard = false;
    try {
      await db.query("BEGIN");
      await db.query("SET LOCAL lock_timeout='3s'; SET LOCAL statement_timeout='8s'; SET LOCAL idle_in_transaction_session_timeout='10s'");
      await db.query("SELECT pg_advisory_xact_lock(hashtextextended($1,0))",[owner]);
      let result;
      if (!transient && (key || coalesce)) {
        const {rows:[prior]} = await db.query(
          `SELECT request_key,digest,revision FROM cielata.write_receipts
           WHERE owner=$1 AND ((request_key=$2 AND created>clock_timestamp()-interval '24 hours')
           OR ($4 AND digest=$3 AND created>clock_timestamp()-interval '3 seconds'))
           ORDER BY (request_key=$2) DESC LIMIT 1`,[owner,key,digest,coalesce]);
        if (prior && prior.digest !== digest) {
          await db.query("ROLLBACK");
          return c.json({error:"Request key already used"},409);
        }
        if (prior) {
          c.header("Idempotency-Replayed","true");
          if (route === "/") result = c.json({revision:Number(prior.revision)});
          else if (route === "/room" && b.action === "leave") result = c.json({});
          else result = await handle(c,db,{...b,action:route === "/room"?"replay":"list"});
        }
        if (!result) result = await handle(c,db,b);
        if (result.ok && (!prior || prior.request_key !== key) && (key || !prior)) {
          const revision = route === "/" ? (await result.clone().json()).revision : null;
          await db.query(`DELETE FROM cielata.write_receipts WHERE ctid IN
            (SELECT ctid FROM cielata.write_receipts WHERE created<clock_timestamp()-interval '24 hours'
             ORDER BY created LIMIT 128 FOR UPDATE SKIP LOCKED)`);
          await db.query(`INSERT INTO cielata.write_receipts(owner,request_key,digest,revision)
            VALUES($1,$2,$3,$4) ON CONFLICT(owner,request_key) DO UPDATE SET
            digest=excluded.digest,revision=excluded.revision,created=clock_timestamp()`,
            [owner,key || digest,digest,revision]);
        }
      } else result = await handle(c,db,b);
      await db.query(result.ok ? "COMMIT" : "ROLLBACK");
      return result;
    } catch (err) {
      try { await db.query("ROLLBACK"); } catch { discard=true; }
      if (err.code === "23505") return c.json({error:"Conflicting change"},409);
      throw err;
    } finally { db.release(discard); }
  };
}
