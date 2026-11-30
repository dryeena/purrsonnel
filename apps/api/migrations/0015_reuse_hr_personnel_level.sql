-- Prefer an administrator's existing HR level over the automatically created
-- fallback. Never remove a level that is assigned or referenced by a position.
WITH replacement AS (
 SELECT DISTINCT ON (auto.workspace_id) auto.workspace_id,auto.id AS old_id,existing.rank AS new_rank
 FROM personnel_levels auto
 JOIN personnel_levels existing ON existing.workspace_id=auto.workspace_id AND existing.id<>auto.id
 JOIN workspace_memberships member ON member.workspace_id=existing.workspace_id AND member.personnel_level_id=existing.id AND member.role='hr'
 WHERE auto.slug='hr-' || replace(auto.workspace_id::text,'-','') AND auto.rank=35
  AND lower(trim(existing.label))='hr' AND existing.active
  AND NOT EXISTS(SELECT 1 FROM workspace_memberships m WHERE m.personnel_level_id=auto.id)
  AND NOT EXISTS(SELECT 1 FROM users u WHERE u.personnel_level_id=auto.id)
  AND NOT EXISTS(SELECT 1 FROM position_levels p WHERE p.personnel_level_id=auto.id)
  AND NOT EXISTS(SELECT 1 FROM position_postings p WHERE p.personnel_level_id=auto.id)
 ORDER BY auto.workspace_id,existing.rank,existing.id
)
UPDATE workspace_permission_thresholds t SET minimum_rank=r.new_rank
FROM replacement r WHERE t.workspace_id=r.workspace_id AND t.source='hr_default' AND t.minimum_rank=35;

DELETE FROM personnel_levels auto WHERE auto.slug='hr-' || replace(auto.workspace_id::text,'-','') AND auto.rank=35
 AND EXISTS(SELECT 1 FROM personnel_levels existing JOIN workspace_memberships m ON m.workspace_id=existing.workspace_id AND m.personnel_level_id=existing.id AND m.role='hr'
            WHERE existing.workspace_id=auto.workspace_id AND existing.id<>auto.id AND lower(trim(existing.label))='hr' AND existing.active)
 AND NOT EXISTS(SELECT 1 FROM workspace_memberships m WHERE m.personnel_level_id=auto.id)
 AND NOT EXISTS(SELECT 1 FROM users u WHERE u.personnel_level_id=auto.id)
 AND NOT EXISTS(SELECT 1 FROM position_levels p WHERE p.personnel_level_id=auto.id)
 AND NOT EXISTS(SELECT 1 FROM position_postings p WHERE p.personnel_level_id=auto.id);

CREATE FUNCTION ensure_workspace_hr_level(workspace uuid) RETURNS uuid LANGUAGE plpgsql AS $$
DECLARE level_id uuid;
BEGIN
 SELECT l.id INTO level_id FROM personnel_levels l WHERE l.workspace_id=workspace AND l.active AND lower(trim(l.label))='hr'
 ORDER BY NOT EXISTS(SELECT 1 FROM workspace_memberships m WHERE m.workspace_id=workspace AND m.personnel_level_id=l.id AND m.role='hr'),
  (l.slug='hr-' || replace(workspace::text,'-','')),l.rank,l.id LIMIT 1;
 IF level_id IS NULL THEN
  INSERT INTO personnel_levels(workspace_id,slug,label,rank)
  VALUES(workspace,'hr-' || replace(workspace::text,'-',''),'HR',35) ON CONFLICT DO NOTHING;
  SELECT id INTO level_id FROM personnel_levels WHERE workspace_id=workspace AND rank=35 AND active;
 END IF;
 IF level_id IS NULL THEN RAISE EXCEPTION 'An active HR rank is required' USING ERRCODE='22023'; END IF;
 RETURN level_id;
END
$$;

CREATE OR REPLACE FUNCTION initialize_workspace_hr_rank() RETURNS trigger LANGUAGE plpgsql AS $$
DECLARE hr_level uuid; hr_rank integer;
BEGIN
 IF NEW.role<>'hr' THEN RETURN NEW; END IF;
 hr_level:=ensure_workspace_hr_level(NEW.workspace_id);
 SELECT rank INTO hr_rank FROM personnel_levels WHERE id=hr_level;
 INSERT INTO workspace_permission_thresholds(workspace_id,permission,minimum_rank,source)
 SELECT NEW.workspace_id,p.permission,hr_rank,'hr_default' FROM unnest(ARRAY['requests.send','people.read','people.edit','people.bulk_update',
  'organization.manage','terms.manage','terms.read_compliance','volunteer.time.submit','volunteer.time.approve',
  'volunteer.time.admin','positions.manage','applications.submit','applications.review','interviews.manage',
  'interviews.decide','interviews.finalize','audit.read']) p(permission)
 WHERE NOT EXISTS(SELECT 1 FROM workspace_permission_disabled d WHERE d.workspace_id=NEW.workspace_id AND d.permission=p.permission)
 ON CONFLICT(workspace_id,permission) DO NOTHING;
 UPDATE workspace_memberships m SET personnel_level_id=hr_level,volunteer_eligible=false
 WHERE m.workspace_id=NEW.workspace_id AND m.user_id=NEW.user_id
 AND COALESCE((SELECT rank FROM personnel_levels l WHERE l.id=m.personnel_level_id),0)<hr_rank;
 IF NEW.workspace_id='00000000-0000-4000-8000-000000000001' THEN
  UPDATE users u SET personnel_level_id=m.personnel_level_id,volunteer_eligible=m.volunteer_eligible
  FROM workspace_memberships m WHERE m.workspace_id=NEW.workspace_id AND m.user_id=NEW.user_id AND u.id=m.user_id;
 END IF;
 RETURN NEW;
END
$$;

CREATE OR REPLACE FUNCTION set_workspace_role(actor uuid, workspace uuid, member uuid, new_role text)
RETURNS void LANGUAGE plpgsql AS $$
DECLARE previous_role text; current_rank integer; hr_level uuid; hr_rank integer;
BEGIN
 IF new_role NOT IN ('member','hr') OR new_role IS NULL THEN RAISE EXCEPTION 'Invalid workspace role' USING ERRCODE='22023'; END IF;
 IF NOT has_workspace_permission(actor,workspace,'workspace.roles.manage',NULL) THEN RAISE EXCEPTION 'Not authorized to manage workspace roles' USING ERRCODE='42501'; END IF;
 SELECT m.role,COALESCE(l.rank,0) INTO previous_role,current_rank FROM workspace_memberships m
 LEFT JOIN personnel_levels l ON l.id=m.personnel_level_id WHERE m.workspace_id=workspace AND m.user_id=member FOR UPDATE OF m;
 IF NOT FOUND THEN RAISE EXCEPTION 'Workspace member not found' USING ERRCODE='P0002'; END IF;
 IF previous_role<>new_role THEN
  IF new_role='hr' THEN
   hr_level:=ensure_workspace_hr_level(workspace);
   SELECT rank INTO hr_rank FROM personnel_levels WHERE id=hr_level;
   IF current_rank<hr_rank AND NOT EXISTS(SELECT 1 FROM system_administrators WHERE user_id=actor)
    AND EXISTS(SELECT 1 FROM workspace_permission_thresholds WHERE workspace_id=workspace AND permission='settings.manage' AND minimum_rank<=hr_rank) THEN
    RAISE EXCEPTION 'Only a system administrator can grant a settings-enabled level' USING ERRCODE='42501';
   END IF;
   UPDATE workspace_memberships SET role=new_role,personnel_level_id=CASE WHEN current_rank<hr_rank THEN hr_level ELSE personnel_level_id END,
    volunteer_eligible=false WHERE workspace_id=workspace AND user_id=member;
  ELSE
   UPDATE workspace_memberships SET role=new_role WHERE workspace_id=workspace AND user_id=member;
  END IF;
  INSERT INTO audit_events(workspace_id,actor_user_id,action,resource_type,resource_id,scope_json,before_json,after_json)
  VALUES(workspace,actor,'workspace.role_changed','user',member,jsonb_build_object('workspace_id',workspace),
   jsonb_build_object('role',previous_role),jsonb_build_object('role',new_role));
 END IF;
END
$$;
