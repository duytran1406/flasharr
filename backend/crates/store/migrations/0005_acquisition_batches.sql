-- Migration 0005: acquisition batch grouping (ADR 0017).
-- Applied files are never edited (adr/0002); a change is a new numbered file.
--
-- One bulk request (Smart Grab, season grab, collection grab) groups its
-- member acquisitions under a shared client-generated identifier. Both columns
-- are nullable; single-title grabs leave them NULL.

ALTER TABLE acquisitions ADD COLUMN batch_id TEXT;
ALTER TABLE acquisitions ADD COLUMN batch_name TEXT;

CREATE INDEX idx_acquisitions_batch ON acquisitions (batch_id)
    WHERE batch_id IS NOT NULL;
