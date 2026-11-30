-- Development demo defaults approved for the FWA and NYFF workspaces.
-- Existing configuration is never overwritten; system administrator access remains separate.
BEGIN;
INSERT INTO personnel_levels(workspace_id,slug,label,rank)
SELECT w.id, level.slug, level.label, level.rank
FROM workspaces w CROSS JOIN (VALUES ('lead','Lead',20),('director','Director',30)) AS level(slug,label,rank)
WHERE w.name='NYFF'
ON CONFLICT DO NOTHING;
-- Rank 50 is available for optional settings delegation; no person is assigned
-- this level and settings access is not enabled by default.
INSERT INTO personnel_levels(workspace_id,slug,label,rank)
SELECT w.id,'settings-administrator','Settings administrator',50
FROM workspaces w WHERE w.name IN ('FWA','NYFF')
ON CONFLICT DO NOTHING;

INSERT INTO workspace_permission_thresholds(workspace_id,permission,minimum_rank,source)
SELECT w.id, capability.permission, capability.rank, 'demo_default'
FROM workspaces w CROSS JOIN (VALUES
 ('requests.send',10), ('applications.submit',10), ('volunteer.time.approve',10),
 ('people.read',20), ('people.edit',20), ('positions.manage',20),
 ('applications.review',20), ('interviews.manage',20), ('interviews.decide',20),
 ('interviews.finalize',20)
) AS capability(permission,rank)
WHERE w.name IN ('FWA','NYFF') AND NOT EXISTS(SELECT 1 FROM workspace_permission_disabled d WHERE d.workspace_id=w.id AND d.permission=capability.permission)
ON CONFLICT(workspace_id,permission) DO UPDATE SET minimum_rank=EXCLUDED.minimum_rank,source='demo_default'
WHERE workspace_permission_thresholds.source='hr_default';
COMMIT;
