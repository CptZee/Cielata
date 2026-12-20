BEGIN;
CREATE SCHEMA IF NOT EXISTS cielata;
REVOKE ALL ON SCHEMA cielata FROM PUBLIC;
CREATE TABLE IF NOT EXISTS cielata.library (
  user_id uuid PRIMARY KEY REFERENCES neon_auth."user"(id) ON DELETE CASCADE,
  revision bigint NOT NULL DEFAULT 1 CHECK (revision > 0),
  snapshot jsonb NOT NULL CHECK (jsonb_typeof(snapshot) = 'object'),
  updated_at timestamptz NOT NULL DEFAULT now()
);
REVOKE ALL ON cielata.library FROM PUBLIC;
CREATE TABLE IF NOT EXISTS cielata.posts (
 id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
 author uuid NOT NULL REFERENCES neon_auth."user"(id) ON DELETE CASCADE,
 media text NOT NULL,
 channel text NOT NULL CHECK(channel IN ('reviews','comments','chat')),
 body text NOT NULL CHECK(length(body) BETWEEN 1 AND 1500),
 score integer CHECK(score BETWEEN 1 AND 10),
 seconds integer CHECK(seconds BETWEEN 0 AND 604800),
 created timestamptz NOT NULL DEFAULT now(),
 CHECK ((channel='reviews')=(score IS NOT NULL)),
 CHECK ((channel='chat')=(seconds IS NOT NULL))
);
CREATE INDEX IF NOT EXISTS posts_feed ON cielata.posts(media,channel,id DESC);
CREATE INDEX IF NOT EXISTS posts_author ON cielata.posts(author,created DESC);
CREATE UNIQUE INDEX IF NOT EXISTS one_review ON cielata.posts(author,media) WHERE channel='reviews';
CREATE TABLE IF NOT EXISTS cielata.reactions (
 post bigint REFERENCES cielata.posts(id) ON DELETE CASCADE,
 viewer uuid REFERENCES neon_auth."user"(id) ON DELETE CASCADE,
 action text CHECK(action IN ('like','report')),
 PRIMARY KEY(post,viewer,action)
);
REVOKE ALL ON cielata.posts,cielata.reactions FROM PUBLIC;
CREATE TABLE IF NOT EXISTS cielata.rooms(
 code text PRIMARY KEY,
 host uuid NOT NULL UNIQUE REFERENCES neon_auth."user"(id) ON DELETE CASCADE,
 state jsonb NOT NULL,
 heartbeat timestamptz NOT NULL DEFAULT clock_timestamp()
);
REVOKE ALL ON cielata.rooms FROM PUBLIC;
CREATE TABLE IF NOT EXISTS cielata.members (
 uid uuid PRIMARY KEY REFERENCES neon_auth."user"(id) ON DELETE CASCADE,
 handle text UNIQUE NOT NULL CHECK(handle ~ '^[a-z0-9_]{3,24}$')
);
CREATE TABLE IF NOT EXISTS cielata.follows (
 src uuid REFERENCES cielata.members(uid) ON DELETE CASCADE,
 dst uuid REFERENCES cielata.members(uid) ON DELETE CASCADE,
 PRIMARY KEY(src,dst), CHECK(src<>dst)
);
CREATE TABLE IF NOT EXISTS cielata.messages (
 id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
 src uuid REFERENCES cielata.members(uid) ON DELETE CASCADE,
 dst uuid REFERENCES cielata.members(uid) ON DELETE CASCADE,
 body text NOT NULL CHECK(length(body) BETWEEN 1 AND 600),
 created timestamptz DEFAULT now()
);
CREATE INDEX IF NOT EXISTS messages_pair ON cielata.messages(src,dst,id DESC);
CREATE TABLE IF NOT EXISTS cielata.picks (
 owner uuid REFERENCES cielata.members(uid) ON DELETE CASCADE,
 media text NOT NULL, kind text NOT NULL, title text NOT NULL,
 collection text NOT NULL, public boolean NOT NULL DEFAULT false,
 PRIMARY KEY(owner,media)
);
CREATE TABLE IF NOT EXISTS cielata.votes (
 owner uuid,media text, voter uuid REFERENCES cielata.members(uid) ON DELETE CASCADE,
 PRIMARY KEY(owner,media,voter),
 FOREIGN KEY(owner,media) REFERENCES cielata.picks(owner,media) ON DELETE CASCADE
);
REVOKE ALL ON cielata.members,cielata.follows,cielata.messages,cielata.picks,cielata.votes FROM PUBLIC;
CREATE TABLE IF NOT EXISTS cielata.skip_timings (
 author uuid NOT NULL REFERENCES neon_auth."user"(id) ON DELETE CASCADE,
 media text NOT NULL CHECK(media ~ '^tt[0-9]{1,12}(:[0-9]{1,6}:[0-9]{1,6})?$'),
 runtime integer NOT NULL CHECK(runtime BETWEEN 2 AND 604800),
 kind text NOT NULL CHECK(kind IN ('intro','outro')),
 start_s integer NOT NULL,
 end_s integer NOT NULL,
 updated_at timestamptz NOT NULL DEFAULT now(),
 PRIMARY KEY(media,runtime,kind,author),
 CHECK(start_s>=0 AND end_s>start_s AND end_s<=runtime AND end_s-start_s<runtime
       AND (kind='outro' OR end_s<runtime))
);
CREATE INDEX IF NOT EXISTS skip_author_time ON cielata.skip_timings(author,updated_at);
REVOKE ALL ON cielata.skip_timings FROM PUBLIC;
CREATE TABLE IF NOT EXISTS cielata.presence (
 member uuid PRIMARY KEY REFERENCES cielata.members(uid) ON DELETE CASCADE,
 activity text NOT NULL CHECK (char_length(activity) BETWEEN 1 AND 160),
 updated_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS presence_time ON cielata.presence(updated_at);
REVOKE ALL ON cielata.presence FROM PUBLIC;
CREATE TABLE IF NOT EXISTS cielata.write_receipts (
 owner uuid NOT NULL REFERENCES neon_auth."user"(id) ON DELETE CASCADE,
 request_key text NOT NULL,
 digest text NOT NULL,
 revision bigint,
 created timestamptz NOT NULL DEFAULT clock_timestamp(),
 PRIMARY KEY(owner,request_key)
);
CREATE INDEX IF NOT EXISTS receipt_expiry ON cielata.write_receipts(created);
CREATE INDEX IF NOT EXISTS receipt_duplicates ON cielata.write_receipts(owner,digest,created);
REVOKE ALL ON cielata.write_receipts FROM PUBLIC;
CREATE TABLE IF NOT EXISTS cielata.launches (
 day date NOT NULL,
 platform text NOT NULL CHECK (platform IN ('desktop','android','ios')),
 total bigint NOT NULL,
 PRIMARY KEY(day, platform)
);
REVOKE ALL ON cielata.launches FROM PUBLIC;
CREATE TABLE IF NOT EXISTS cielata.returns_by_day (
  day integer NOT NULL,
  previous integer NOT NULL,
  total bigint NOT NULL,
  PRIMARY KEY(day,previous)
);
CREATE TABLE IF NOT EXISTS cielata.lifetime (
  singleton boolean PRIMARY KEY CHECK(singleton),
  total bigint NOT NULL DEFAULT 0
);
INSERT INTO cielata.lifetime(singleton) VALUES(true) ON CONFLICT DO NOTHING;
REVOKE ALL ON cielata.returns_by_day, cielata.lifetime FROM PUBLIC;
COMMIT;
