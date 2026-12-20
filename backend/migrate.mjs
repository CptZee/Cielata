import pg from "pg";
import {readFile} from "node:fs/promises";
const db=new pg.Client({connectionString:process.env.DATABASE_URL});
await db.connect();
try {
 await db.query(await readFile(new URL("./schema.sql",import.meta.url),"utf8"));
 const {rows}=await db.query("SELECT count(*)::int AS libraries FROM cielata.library");
 console.log(rows[0]);
} finally { await db.end() }
