BEGIN;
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
