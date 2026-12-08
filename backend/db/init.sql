-- Event store schema for cqrs-es / postgres-es.
-- Idempotent: safe to run repeatedly (used by App::run_migrations).

-- Single table holding every event across all aggregate types.
-- `global_seq` is OURS (not written by postgres-es, whose INSERT lists a fixed
-- column set): an IDENTITY column giving a strict global commit order, needed to
-- reconstruct cross-aggregate ordering (e.g. match completion order) on replay.
CREATE TABLE IF NOT EXISTS events
(
    aggregate_type text                         NOT NULL,
    aggregate_id   text                         NOT NULL,
    sequence       bigint CHECK (sequence >= 0) NOT NULL,
    event_type     text                         NOT NULL,
    event_version  text                         NOT NULL,
    payload        json                         NOT NULL,
    metadata       json                         NOT NULL,
    global_seq     bigint GENERATED ALWAYS AS IDENTITY,
    created_at     timestamptz                  NOT NULL DEFAULT now(),
    PRIMARY KEY (aggregate_type, aggregate_id, sequence)
);

-- Add the column on databases created before it existed (backfills existing rows).
ALTER TABLE events ADD COLUMN IF NOT EXISTS global_seq bigint GENERATED ALWAYS AS IDENTITY;
CREATE INDEX IF NOT EXISTS idx_events_global_seq ON events (global_seq);

-- Wall-clock commit time, OURS too (postgres-es doesn't write it): powers the
-- "en cours depuis" chrono (time of a match's latest MatchStarted event).
-- Backfilled rows get the migration time — only affects matches live right then.
ALTER TABLE events ADD COLUMN IF NOT EXISTS created_at timestamptz NOT NULL DEFAULT now();

-- Tournament of each match, read from its MatchScheduled payload: lets every
-- read replay only one tournament's matches instead of the whole history.
CREATE INDEX IF NOT EXISTS idx_events_match_tournament
    ON events ((payload->'Scheduled'->>'tournament_id'))
    WHERE aggregate_type = 'Match' AND event_type = 'MatchScheduled';

-- Only needed if snapshotting is enabled (not currently used).
CREATE TABLE IF NOT EXISTS snapshots
(
    aggregate_type   text                                 NOT NULL,
    aggregate_id     text                                 NOT NULL,
    last_sequence    bigint CHECK (last_sequence >= 0)    NOT NULL,
    current_snapshot bigint CHECK (current_snapshot >= 0) NOT NULL,
    payload          json                                 NOT NULL,
    PRIMARY KEY (aggregate_type, aggregate_id, last_sequence)
);
