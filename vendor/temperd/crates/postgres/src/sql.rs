//! The table and the five statements. Each operation is exactly one of these.

/// Create the table if it is missing, as one statement.
///
/// Two nodes that start together would otherwise both find it missing and both create it, and one
/// would fail, so the check and the creation happen under a lock that only this statement takes.
/// A table that exists is left alone: altering it would lock it against every running request.
///
/// `COLLATE "C"` gives byte-order listing, the `CHECK` is S3's key limit, and `EXTERNAL` stores big
/// values uncompressed.
pub const CREATE_TABLE: &str = r#"
DO $$
BEGIN
  PERFORM pg_advisory_xact_lock(hashtext('temperd.objects'));
  IF to_regclass('objects') IS NULL THEN
    CREATE TABLE objects (
      key text COLLATE "C" PRIMARY KEY CHECK (octet_length(key) <= 1024),
      etag text NOT NULL,
      bytes bytea NOT NULL
    );
    ALTER TABLE objects ALTER COLUMN bytes SET STORAGE EXTERNAL;
  END IF;
END
$$"#;

/// A write with the condition "absent". `$1` is the key, `$2` the bytes and `$3` their base64
/// SHA-256, or NULL when the sender gave none. One row always comes back: the tag that was stored,
/// or NULL, and whether the checksum was right.
pub const CREATE: &str = "
WITH v AS (SELECT $2::bytea AS b),
ins AS (
  INSERT INTO objects (key, etag, bytes)
  SELECT $1, encode(sha256(b), 'hex'), b FROM v
  WHERE $3::text IS NULL OR encode(sha256(b), 'base64') = $3
  ON CONFLICT DO NOTHING RETURNING etag)
SELECT (SELECT etag FROM ins) AS stored,
       (SELECT $3::text IS NULL OR encode(sha256(b), 'base64') = $3 FROM v) AS checksum_ok";

/// A write with the condition "unchanged". `$4` is the tag the writer last read.
///
/// Two of these that race from the same tag can't both win. The second waits for the first one's
/// lock on the row, and Postgres then checks its condition again against the changed row.
pub const REPLACE: &str = "
WITH v AS (SELECT $2::bytea AS b),
upd AS (
  UPDATE objects SET etag = encode(sha256(v.b), 'hex'), bytes = v.b FROM v
  WHERE key = $1 AND etag = $4
    AND ($3::text IS NULL OR encode(sha256(v.b), 'base64') = $3)
  RETURNING objects.etag)
SELECT (SELECT etag FROM upd) AS stored,
       (SELECT $3::text IS NULL OR encode(sha256(b), 'base64') = $3 FROM v) AS checksum_ok";

/// The read.
pub const READ: &str = "SELECT etag, bytes FROM objects WHERE key = $1";

/// One page of keys in byte order: those that start with `$1` and come after `$2`, the last key of
/// the page before, or all of them when `$2` is NULL. It asks for one key more than a page holds,
/// which is how the store knows whether another page follows.
pub const LIST: &str = "
SELECT key FROM objects
WHERE starts_with(key, $1) AND ($2::text IS NULL OR key > $2)
ORDER BY key LIMIT 1001";

/// The delete. A key that is missing deletes nothing and is no error.
pub const DELETE: &str = "DELETE FROM objects WHERE key = $1";

/// The commit setting of the session that runs this.
pub const READ_COMMIT: &str = "SELECT current_setting('synchronous_commit')";
