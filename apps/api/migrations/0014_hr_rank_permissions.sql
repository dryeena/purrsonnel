-- Preserve workspace HR's ordinary access as configurable rank thresholds.
-- The separate HR role still controls workspace role management and sharing.
ALTER TABLE workspace_permission_thresholds ADD COLUMN source text NOT NULL DEFAULT 'custom';
CREATE TABLE workspace_permission_disabled (
 workspace_id uuid NOT NULL REFERENCES workspaces(id),
 permission text NOT NULL,
 PRIMARY KEY(workspace_id,permission)
);
-- Preserve permissions that an administrator explicitly removed before this
-- migration, using the latest recorded threshold decision in each workspace.
INSERT INTO workspace_permission_disabled(workspace_id,permission)
SELECT latest.workspace_id,latest.permission FROM (
 SELECT DISTINCT ON (workspace_id,after_json->>'permission') workspace_id,
  after_json->>'permission' AS permission,after_json->>'minimum_rank' AS minimum_rank
 FROM audit_events WHERE action='permission.threshold_updated'
  AND after_json ? 'permission' AND after_json ? 'minimum_rank'
 ORDER BY workspace_id,after_json->>'permission',created_at DESC,id DESC
) latest WHERE latest.minimum_rank IS NULL AND latest.permission IS NOT NULL
 AND NOT EXISTS(SELECT 1 FROM workspace_permission_thresholds t WHERE t.workspace_id=latest.workspace_id AND t.permission=latest.permission)
ON CONFLICT DO NOTHING;
INSERT INTO personnel_levels(workspace_id,slug,label,rank)
SELECT DISTINCT m.workspace_id,'hr-' || replace(m.workspace_id::text,'-',''),'HR',35
FROM workspace_memberships m WHERE m.role='hr'
ON CONFLICT DO NOTHING;

DO $$
BEGIN
 IF EXISTS (SELECT 1 FROM workspace_memberships m WHERE m.role='hr'
            AND NOT EXISTS(SELECT 1 FROM personnel_levels l WHERE l.workspace_id=m.workspace_id AND l.rank=35 AND l.active)) THEN
  RAISE EXCEPTION 'An active rank 35 personnel level is required for workspace HR';
 END IF;
END $$;

INSERT INTO workspace_permission_thresholds(workspace_id,permission,minimum_rank,source)
SELECT DISTINCT m.workspace_id,p.permission,35,'hr_default' FROM workspace_memberships m
CROSS JOIN unnest(ARRAY['requests.send','people.read','people.edit','people.bulk_update',
 'organization.manage','terms.manage','terms.read_compliance','volunteer.time.submit',
 'volunteer.time.approve','volunteer.time.admin','positions.manage','applications.submit',
 'applications.review','interviews.manage','interviews.decide','interviews.finalize','audit.read']) p(permission)
WHERE m.role='hr' AND NOT EXISTS(SELECT 1 FROM workspace_permission_disabled d WHERE d.workspace_id=m.workspace_id AND d.permission=p.permission)
ON CONFLICT(workspace_id,permission) DO NOTHING;

UPDATE workspace_memberships m SET personnel_level_id=hr.id,volunteer_eligible=false
FROM personnel_levels hr WHERE m.role='hr' AND hr.workspace_id=m.workspace_id AND hr.rank=35
AND COALESCE((SELECT rank FROM personnel_levels old WHERE old.id=m.personnel_level_id),0)<35;
UPDATE users u SET personnel_level_id=m.personnel_level_id,volunteer_eligible=m.volunteer_eligible
FROM workspace_memberships m WHERE m.workspace_id='00000000-0000-4000-8000-000000000001'
AND m.role='hr' AND u.id=m.user_id;

CREATE OR REPLACE FUNCTION has_workspace_permission(actor uuid, workspace uuid, capability text, dept uuid)
RETURNS boolean LANGUAGE sql STABLE AS $$
 SELECT EXISTS (
  SELECT 1 FROM workspaces w JOIN users u ON u.id=actor AND u.status='active'
  LEFT JOIN workspace_memberships m ON m.workspace_id=w.id AND m.user_id=u.id
  LEFT JOIN personnel_levels l ON l.id=m.personnel_level_id AND l.workspace_id=w.id AND l.active
  WHERE w.id=workspace AND w.active
   AND (dept IS NULL OR EXISTS (SELECT 1 FROM departments d WHERE d.id=dept AND d.workspace_id=workspace))
   AND (EXISTS (SELECT 1 FROM system_administrators s WHERE s.user_id=actor)
    OR (m.user_id IS NOT NULL AND m.status='active' AND (
      (capability='workspace.roles.manage' AND m.role='hr')
      OR (capability<>'workspace.roles.manage' AND EXISTS (
        SELECT 1 FROM workspace_permission_thresholds t WHERE t.workspace_id=workspace
         AND t.permission=capability AND l.rank>=t.minimum_rank
      ))
    )))
 )
$$;

-- New HR memberships receive the same rank-based defaults as migrated HR.
-- Creating ordinary members never changes a workspace's permission settings.
CREATE FUNCTION initialize_workspace_hr_rank() RETURNS trigger LANGUAGE plpgsql AS $$
DECLARE hr_level uuid;
BEGIN
 IF NEW.role <> 'hr' THEN RETURN NEW; END IF;
 INSERT INTO personnel_levels(workspace_id,slug,label,rank)
 VALUES(NEW.workspace_id,'hr-' || replace(NEW.workspace_id::text,'-',''),'HR',35) ON CONFLICT DO NOTHING;
 SELECT id INTO hr_level FROM personnel_levels WHERE workspace_id=NEW.workspace_id AND rank=35 AND active;
 IF hr_level IS NULL THEN RAISE EXCEPTION 'An active HR rank is required' USING ERRCODE='22023'; END IF;
 INSERT INTO workspace_permission_thresholds(workspace_id,permission,minimum_rank,source)
 SELECT NEW.workspace_id,p.permission,35,'hr_default' FROM unnest(ARRAY['requests.send','people.read','people.edit','people.bulk_update',
  'organization.manage','terms.manage','terms.read_compliance','volunteer.time.submit','volunteer.time.approve',
  'volunteer.time.admin','positions.manage','applications.submit','applications.review','interviews.manage',
  'interviews.decide','interviews.finalize','audit.read']) p(permission)
 WHERE NOT EXISTS(SELECT 1 FROM workspace_permission_disabled d WHERE d.workspace_id=NEW.workspace_id AND d.permission=p.permission)
 ON CONFLICT(workspace_id,permission) DO NOTHING;
 UPDATE workspace_memberships m SET personnel_level_id=hr_level,volunteer_eligible=false
 WHERE m.workspace_id=NEW.workspace_id AND m.user_id=NEW.user_id
 AND COALESCE((SELECT rank FROM personnel_levels l WHERE l.id=m.personnel_level_id),0)<35;
 IF NEW.workspace_id='00000000-0000-4000-8000-000000000001' THEN
  UPDATE users u SET personnel_level_id=m.personnel_level_id,volunteer_eligible=m.volunteer_eligible
  FROM workspace_memberships m WHERE m.workspace_id=NEW.workspace_id AND m.user_id=NEW.user_id AND u.id=m.user_id;
 END IF;
 RETURN NEW;
END
$$;
CREATE TRIGGER initialize_workspace_hr_rank_after_role
 AFTER INSERT OR UPDATE OF role ON workspace_memberships
 FOR EACH ROW WHEN (NEW.role='hr') EXECUTE FUNCTION initialize_workspace_hr_rank();

CREATE OR REPLACE FUNCTION set_workspace_role(actor uuid, workspace uuid, member uuid, new_role text)
RETURNS void LANGUAGE plpgsql AS $$
DECLARE previous_role text; current_rank integer; hr_level uuid;
BEGIN
 IF new_role NOT IN ('member','hr') OR new_role IS NULL THEN
  RAISE EXCEPTION 'Invalid workspace role' USING ERRCODE='22023';
 END IF;
 IF NOT has_workspace_permission(actor,workspace,'workspace.roles.manage',NULL) THEN
  RAISE EXCEPTION 'Not authorized to manage workspace roles' USING ERRCODE='42501';
 END IF;
 SELECT m.role,COALESCE(l.rank,0) INTO previous_role,current_rank
 FROM workspace_memberships m LEFT JOIN personnel_levels l ON l.id=m.personnel_level_id
 WHERE m.workspace_id=workspace AND m.user_id=member FOR UPDATE OF m;
 IF NOT FOUND THEN RAISE EXCEPTION 'Workspace member not found' USING ERRCODE='P0002'; END IF;
 IF previous_role <> new_role THEN
  IF new_role='hr' THEN
   INSERT INTO personnel_levels(workspace_id,slug,label,rank)
   VALUES(workspace,'hr-' || replace(workspace::text,'-',''),'HR',35) ON CONFLICT DO NOTHING;
   SELECT id INTO hr_level FROM personnel_levels WHERE workspace_id=workspace AND rank=35 AND active;
   IF hr_level IS NULL THEN RAISE EXCEPTION 'An active HR rank is required' USING ERRCODE='22023'; END IF;
   IF current_rank<35 AND NOT EXISTS(SELECT 1 FROM system_administrators WHERE user_id=actor)
      AND EXISTS(SELECT 1 FROM workspace_permission_thresholds WHERE workspace_id=workspace AND permission='settings.manage' AND minimum_rank<=35) THEN
    RAISE EXCEPTION 'Only a system administrator can grant a settings-enabled level' USING ERRCODE='42501';
   END IF;
   INSERT INTO workspace_permission_thresholds(workspace_id,permission,minimum_rank,source)
   SELECT workspace,p.permission,35,'hr_default' FROM unnest(ARRAY['requests.send','people.read','people.edit','people.bulk_update',
    'organization.manage','terms.manage','terms.read_compliance','volunteer.time.submit','volunteer.time.approve',
    'volunteer.time.admin','positions.manage','applications.submit','applications.review','interviews.manage',
    'interviews.decide','interviews.finalize','audit.read']) p(permission)
   WHERE NOT EXISTS(SELECT 1 FROM workspace_permission_disabled d WHERE d.workspace_id=workspace AND d.permission=p.permission)
   ON CONFLICT(workspace_id,permission) DO NOTHING;
   UPDATE workspace_memberships SET role=new_role,
    personnel_level_id=CASE WHEN current_rank<35 THEN hr_level ELSE personnel_level_id END,
    volunteer_eligible=false WHERE workspace_id=workspace AND user_id=member;
   IF workspace='00000000-0000-4000-8000-000000000001' THEN
    UPDATE users u SET personnel_level_id=m.personnel_level_id,volunteer_eligible=false,updated_at=now()
    FROM workspace_memberships m WHERE m.workspace_id=workspace AND m.user_id=member AND u.id=m.user_id;
   END IF;
  ELSE
   UPDATE workspace_memberships SET role=new_role WHERE workspace_id=workspace AND user_id=member;
  END IF;
  INSERT INTO audit_events(workspace_id,actor_user_id,action,resource_type,resource_id,scope_json,before_json,after_json)
  VALUES(workspace,actor,'workspace.role_changed','user',member,jsonb_build_object('workspace_id',workspace),
   jsonb_build_object('role',previous_role),jsonb_build_object('role',new_role));
 END IF;
END
$$;
