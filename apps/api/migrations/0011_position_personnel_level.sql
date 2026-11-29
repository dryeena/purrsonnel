-- Preserve historical mappings while allowing positions to select a personnel level directly.
ALTER TABLE position_postings ADD COLUMN personnel_level_id uuid;
UPDATE position_postings p SET personnel_level_id = l.personnel_level_id
FROM position_levels l WHERE l.id=p.position_level_id AND l.workspace_id=p.workspace_id;
ALTER TABLE position_postings ALTER COLUMN position_level_id DROP NOT NULL;
ALTER TABLE position_postings ADD CONSTRAINT posting_personnel_level_same_workspace
 FOREIGN KEY(personnel_level_id,workspace_id) REFERENCES personnel_levels(id,workspace_id);
