-- Shared identities remain in users; workspace membership is independent of employment
-- and department membership. Existing installations retain all existing people.
CREATE TABLE workspaces (
 id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
 name text NOT NULL CHECK (length(trim(name)) BETWEEN 1 AND 120),
 created_at timestamptz NOT NULL DEFAULT now(),
 active boolean NOT NULL DEFAULT true
);
CREATE UNIQUE INDEX workspaces_name_unique ON workspaces(lower(trim(name)));
CREATE TABLE workspace_memberships (
 workspace_id uuid NOT NULL REFERENCES workspaces(id),
 user_id uuid NOT NULL REFERENCES users(id),
 personnel_level_id uuid REFERENCES personnel_levels(id),
 primary_department_id uuid REFERENCES departments(id),
 volunteer_eligible boolean NOT NULL DEFAULT false,
 status text NOT NULL DEFAULT 'active' CHECK (status IN ('pending_identity', 'active', 'inactive', 'former')),
 role text NOT NULL DEFAULT 'member' CHECK (role IN ('member', 'hr')),
 joined_at timestamptz NOT NULL DEFAULT now(),
 CHECK (NOT volunteer_eligible OR personnel_level_id IS NULL),
 PRIMARY KEY (workspace_id,user_id)
);
INSERT INTO workspaces(id,name) VALUES ('00000000-0000-4000-8000-000000000001','FWA');
INSERT INTO workspace_memberships(workspace_id,user_id,personnel_level_id,primary_department_id,volunteer_eligible,status)
 SELECT '00000000-0000-4000-8000-000000000001',id,personnel_level_id,primary_department_id,
        volunteer_eligible AND personnel_level_id IS NULL,status FROM users;
CREATE INDEX workspace_memberships_user ON workspace_memberships(user_id,workspace_id);

-- System administrators are global identities, not workspace memberships.
-- Preserve existing explicitly granted system administrators during migration.
CREATE TABLE system_administrators (
 user_id uuid PRIMARY KEY REFERENCES users(id)
);
INSERT INTO system_administrators(user_id)
 SELECT DISTINCT user_id FROM permission_grants
 WHERE permission='settings.manage' AND scope_type='global';
-- An existing bulk-update grant alone does not prove that somebody is HR.
-- Preserve grants as they are; system administrators can explicitly assign HR.
-- The built-in development identity is the only unambiguous seeded HR account.
UPDATE workspace_memberships m SET role='hr'
 FROM users u
 WHERE u.id=m.user_id AND u.dev_identity AND u.email='dev.hr@purrsonnel.local';
ALTER TABLE divisions ADD COLUMN workspace_id uuid NOT NULL DEFAULT '00000000-0000-4000-8000-000000000001' REFERENCES workspaces(id);
ALTER TABLE departments ADD COLUMN workspace_id uuid NOT NULL DEFAULT '00000000-0000-4000-8000-000000000001' REFERENCES workspaces(id);
ALTER TABLE event_editions ADD COLUMN workspace_id uuid NOT NULL DEFAULT '00000000-0000-4000-8000-000000000001' REFERENCES workspaces(id);
ALTER TABLE terms ADD COLUMN workspace_id uuid NOT NULL DEFAULT '00000000-0000-4000-8000-000000000001' REFERENCES workspaces(id);
ALTER TABLE permission_grants ADD COLUMN workspace_id uuid NOT NULL DEFAULT '00000000-0000-4000-8000-000000000001' REFERENCES workspaces(id);
ALTER TABLE profile_field_definitions ADD COLUMN workspace_id uuid NOT NULL DEFAULT '00000000-0000-4000-8000-000000000001' REFERENCES workspaces(id);
ALTER TABLE organization_default_questions ADD COLUMN workspace_id uuid NOT NULL DEFAULT '00000000-0000-4000-8000-000000000001' REFERENCES workspaces(id);
ALTER TABLE user_departments ADD COLUMN workspace_id uuid NOT NULL DEFAULT '00000000-0000-4000-8000-000000000001' REFERENCES workspaces(id);
ALTER TABLE user_service_years ADD COLUMN workspace_id uuid NOT NULL DEFAULT '00000000-0000-4000-8000-000000000001' REFERENCES workspaces(id);
ALTER TABLE user_service_years DROP CONSTRAINT user_service_years_pkey;
ALTER TABLE user_service_years ADD PRIMARY KEY(workspace_id,user_id,year);
ALTER TABLE event_shifts ADD COLUMN workspace_id uuid NOT NULL DEFAULT '00000000-0000-4000-8000-000000000001' REFERENCES workspaces(id);
ALTER TABLE personnel_levels ADD COLUMN workspace_id uuid NOT NULL DEFAULT '00000000-0000-4000-8000-000000000001' REFERENCES workspaces(id);
ALTER TABLE position_levels ADD COLUMN workspace_id uuid NOT NULL DEFAULT '00000000-0000-4000-8000-000000000001' REFERENCES workspaces(id);
-- Workspace-owned records retain their original workspace during migration.
-- Child evidence such as signatures and interview notes follows its parent.
ALTER TABLE manager_relationships ADD COLUMN workspace_id uuid NOT NULL DEFAULT '00000000-0000-4000-8000-000000000001' REFERENCES workspaces(id);
ALTER TABLE volunteer_entries ADD COLUMN workspace_id uuid NOT NULL DEFAULT '00000000-0000-4000-8000-000000000001' REFERENCES workspaces(id);
ALTER TABLE form_templates ADD COLUMN workspace_id uuid NOT NULL DEFAULT '00000000-0000-4000-8000-000000000001' REFERENCES workspaces(id);
ALTER TABLE position_postings ADD COLUMN workspace_id uuid NOT NULL DEFAULT '00000000-0000-4000-8000-000000000001' REFERENCES workspaces(id);
ALTER TABLE service_requests ADD COLUMN workspace_id uuid NOT NULL DEFAULT '00000000-0000-4000-8000-000000000001' REFERENCES workspaces(id);
ALTER TABLE service_requests DROP CONSTRAINT service_requests_sender_user_id_idempotency_key_key;
ALTER TABLE service_requests ADD CONSTRAINT service_requests_workspace_sender_idempotency_unique UNIQUE(workspace_id,sender_user_id,idempotency_key);
ALTER TABLE saved_lists ADD COLUMN workspace_id uuid NOT NULL DEFAULT '00000000-0000-4000-8000-000000000001' REFERENCES workspaces(id);
ALTER TABLE bulk_change_jobs ADD COLUMN workspace_id uuid NOT NULL DEFAULT '00000000-0000-4000-8000-000000000001' REFERENCES workspaces(id);
ALTER TABLE audit_events ADD COLUMN workspace_id uuid NOT NULL DEFAULT '00000000-0000-4000-8000-000000000001' REFERENCES workspaces(id);
ALTER TABLE notifications ADD COLUMN workspace_id uuid NOT NULL DEFAULT '00000000-0000-4000-8000-000000000001' REFERENCES workspaces(id);

-- Names and primary memberships are unique within a workspace, not globally.
ALTER TABLE divisions DROP CONSTRAINT divisions_name_key;
ALTER TABLE departments DROP CONSTRAINT departments_name_key;
ALTER TABLE departments DROP CONSTRAINT departments_slug_key;
ALTER TABLE personnel_levels DROP CONSTRAINT personnel_levels_slug_key;
ALTER TABLE personnel_levels DROP CONSTRAINT personnel_levels_rank_key;
ALTER TABLE position_levels DROP CONSTRAINT position_levels_label_key;
ALTER TABLE profile_field_definitions DROP CONSTRAINT profile_field_definitions_key_key;
CREATE UNIQUE INDEX profile_fields_workspace_key ON profile_field_definitions(workspace_id,key);
ALTER TABLE organization_default_questions DROP CONSTRAINT organization_default_questions_key_key;
CREATE UNIQUE INDEX default_questions_workspace_key ON organization_default_questions(workspace_id,key);
CREATE UNIQUE INDEX divisions_workspace_name ON divisions(workspace_id,name);
CREATE UNIQUE INDEX departments_workspace_name ON departments(workspace_id,name);
CREATE UNIQUE INDEX departments_workspace_slug ON departments(workspace_id,slug);
CREATE UNIQUE INDEX personnel_levels_workspace_slug ON personnel_levels(workspace_id,slug);
CREATE UNIQUE INDEX personnel_levels_workspace_rank ON personnel_levels(workspace_id,rank);
CREATE UNIQUE INDEX position_levels_workspace_label ON position_levels(workspace_id,label);
DROP INDEX one_primary_membership;
CREATE UNIQUE INDEX one_primary_membership ON user_departments(workspace_id,user_id) WHERE is_primary AND ended_at IS NULL;

-- Cross-workspace relationships are invalid even if both referenced IDs exist.
ALTER TABLE divisions ADD CONSTRAINT divisions_id_workspace_unique UNIQUE(id,workspace_id);
ALTER TABLE departments ADD CONSTRAINT departments_id_workspace_unique UNIQUE(id,workspace_id);
ALTER TABLE event_editions ADD CONSTRAINT events_id_workspace_unique UNIQUE(id,workspace_id);
ALTER TABLE personnel_levels ADD CONSTRAINT personnel_levels_id_workspace_unique UNIQUE(id,workspace_id);
ALTER TABLE position_levels ADD CONSTRAINT position_levels_id_workspace_unique UNIQUE(id,workspace_id);
ALTER TABLE workspace_memberships ADD CONSTRAINT membership_level_same_workspace
 FOREIGN KEY(personnel_level_id,workspace_id) REFERENCES personnel_levels(id,workspace_id);
ALTER TABLE position_levels ADD CONSTRAINT position_personnel_level_same_workspace
 FOREIGN KEY(personnel_level_id,workspace_id) REFERENCES personnel_levels(id,workspace_id);
ALTER TABLE position_postings ADD CONSTRAINT posting_position_level_same_workspace
 FOREIGN KEY(position_level_id,workspace_id) REFERENCES position_levels(id,workspace_id);
ALTER TABLE workspace_memberships ADD CONSTRAINT primary_department_same_workspace
 FOREIGN KEY(primary_department_id,workspace_id) REFERENCES departments(id,workspace_id);
ALTER TABLE departments ADD CONSTRAINT department_division_same_workspace
 FOREIGN KEY(division_id,workspace_id) REFERENCES divisions(id,workspace_id);
ALTER TABLE user_departments ADD CONSTRAINT membership_department_same_workspace
 FOREIGN KEY(department_id,workspace_id) REFERENCES departments(id,workspace_id);
ALTER TABLE event_shifts ADD CONSTRAINT shift_department_same_workspace
 FOREIGN KEY(department_id,workspace_id) REFERENCES departments(id,workspace_id);
ALTER TABLE event_shifts ADD CONSTRAINT shift_event_same_workspace
 FOREIGN KEY(event_edition_id,workspace_id) REFERENCES event_editions(id,workspace_id);
ALTER TABLE manager_relationships ADD CONSTRAINT manager_department_same_workspace
 FOREIGN KEY(department_id,workspace_id) REFERENCES departments(id,workspace_id);
ALTER TABLE volunteer_entries ADD CONSTRAINT volunteer_department_same_workspace
 FOREIGN KEY(department_id,workspace_id) REFERENCES departments(id,workspace_id);
ALTER TABLE volunteer_entries ADD CONSTRAINT volunteer_event_same_workspace
 FOREIGN KEY(event_edition_id,workspace_id) REFERENCES event_editions(id,workspace_id);
ALTER TABLE form_templates ADD CONSTRAINT template_department_same_workspace
 FOREIGN KEY(department_id,workspace_id) REFERENCES departments(id,workspace_id);
ALTER TABLE position_postings ADD CONSTRAINT posting_department_same_workspace
 FOREIGN KEY(department_id,workspace_id) REFERENCES departments(id,workspace_id);
ALTER TABLE service_requests ADD CONSTRAINT request_department_same_workspace
 FOREIGN KEY(recipient_department_id,workspace_id) REFERENCES departments(id,workspace_id);
CREATE INDEX departments_workspace ON departments(workspace_id);
CREATE INDEX events_workspace ON event_editions(workspace_id);
CREATE INDEX terms_workspace ON terms(workspace_id);
CREATE INDEX grants_workspace_user ON permission_grants(workspace_id,user_id);

-- Thresholds are copied into workspace-specific policy. The legacy table remains
-- until all callers have been migrated to an explicit workspace context.
CREATE TABLE workspace_permission_thresholds (
 workspace_id uuid NOT NULL REFERENCES workspaces(id),
 permission text NOT NULL,
 minimum_rank integer NOT NULL CHECK(minimum_rank BETWEEN 1 AND 1000),
 PRIMARY KEY(workspace_id,permission)
);
INSERT INTO workspace_permission_thresholds(workspace_id,permission,minimum_rank)
 SELECT '00000000-0000-4000-8000-000000000001',permission,minimum_rank FROM permission_thresholds;

CREATE FUNCTION has_workspace_permission(actor uuid, workspace uuid, capability text, dept uuid)
RETURNS boolean LANGUAGE sql STABLE AS $$
 SELECT EXISTS(
   SELECT 1 FROM workspaces w
   JOIN users u ON u.id=actor AND u.status='active'
   LEFT JOIN workspace_memberships m ON m.workspace_id=w.id AND m.user_id=u.id
   LEFT JOIN personnel_levels l ON l.id=m.personnel_level_id AND l.active
   WHERE w.id=workspace AND w.active
   AND (dept IS NULL OR EXISTS(SELECT 1 FROM departments d WHERE d.id=dept AND d.workspace_id=workspace))
   AND (
     EXISTS(SELECT 1 FROM system_administrators s WHERE s.user_id=actor)
     OR (m.user_id IS NOT NULL AND m.status='active' AND capability <> 'settings.manage' AND (
     (m.role='hr' AND capability IN (
       'workspace.roles.manage', 'requests.send', 'people.read', 'people.edit',
       'people.bulk_update', 'organization.manage', 'terms.manage', 'terms.read_compliance',
       'volunteer.time.submit', 'volunteer.time.approve', 'volunteer.time.admin',
       'positions.manage', 'applications.submit', 'applications.review',
       'interviews.manage', 'interviews.decide', 'interviews.finalize', 'audit.read'
     ))
     OR (capability <> 'workspace.roles.manage' AND (EXISTS(SELECT 1 FROM permission_grants g WHERE g.user_id=actor AND g.workspace_id=workspace AND g.permission=capability
       AND (g.scope_type='global' OR (g.scope_type='department' AND g.scope_id=dept)
         OR (g.scope_type='division' AND EXISTS(SELECT 1 FROM departments d WHERE d.id=dept AND d.workspace_id=workspace AND d.division_id=g.scope_id))))
     OR EXISTS(SELECT 1 FROM workspace_permission_thresholds t WHERE t.workspace_id=workspace AND t.permission=capability AND l.rank>=t.minimum_rank)))
     ))
   )
 )
$$;

-- Scope person visibility to memberships and departments in the chosen workspace.
CREATE FUNCTION visible_workspace_person(actor uuid, workspace uuid, subject uuid, capability text)
RETURNS boolean LANGUAGE sql STABLE AS $$
 SELECT EXISTS (
   SELECT 1 FROM workspace_memberships m
   WHERE m.workspace_id=workspace AND m.user_id=subject
     AND (has_workspace_permission(actor,workspace,capability,NULL)
       OR EXISTS (SELECT 1 FROM user_departments d
                  WHERE d.workspace_id=workspace AND d.user_id=subject AND d.ended_at IS NULL
                    AND has_workspace_permission(actor,workspace,capability,d.department_id)))
 )
$$;

-- Policy audiences are determined by the person's membership in this workspace,
-- rather than by the legacy identity-level personnel fields.
CREATE FUNCTION applicable_workspace_term(term uuid, person uuid, workspace uuid)
RETURNS boolean LANGUAGE sql STABLE AS $$
 SELECT EXISTS (
   SELECT 1 FROM terms t
   JOIN workspace_memberships m ON m.workspace_id=t.workspace_id AND m.user_id=person AND m.status='active'
   JOIN users u ON u.id=m.user_id AND u.status='active'
   LEFT JOIN personnel_levels l ON l.id=m.personnel_level_id AND l.workspace_id=m.workspace_id AND l.active
   WHERE t.id=term AND t.workspace_id=workspace AND t.active AND t.effective_at<=now()
     AND (t.ends_at IS NULL OR t.ends_at>now())
     AND (t.audience='all' OR (t.audience='volunteers' AND m.volunteer_eligible AND m.personnel_level_id IS NULL)
          OR (t.audience='personnel' AND l.rank IS NOT NULL))
     AND (t.minimum_personnel_rank IS NULL OR l.rank>=t.minimum_personnel_rank)
     AND (t.requires_volunteer IS NULL OR t.requires_volunteer=m.volunteer_eligible)
 )
$$;

-- Legacy handlers continue to operate in FWA until converted, and must not
-- treat a grant or department belonging to another workspace as global.
CREATE OR REPLACE FUNCTION has_permission(actor uuid, capability text, dept uuid)
RETURNS boolean LANGUAGE sql STABLE AS $$
 SELECT has_workspace_permission(actor,'00000000-0000-4000-8000-000000000001',capability,dept)
$$;
CREATE OR REPLACE FUNCTION visible_person(actor uuid, subject uuid, capability text)
RETURNS boolean LANGUAGE sql STABLE AS $$
 SELECT visible_workspace_person(actor,'00000000-0000-4000-8000-000000000001',subject,capability)
$$;

-- The legacy directory represents FWA only; newer workspace views must derive
-- employment and department details from workspace_memberships instead.
CREATE OR REPLACE VIEW people_directory AS
 SELECT u.id,u.myfwa_id,u.display_name,u.status,u.primary_department_id,u.personnel_level_id,
 u.volunteer_eligible,u.created_at,u.updated_at,l.label AS level,l.rank,d.name AS department,
 COALESCE((SELECT jsonb_agg(jsonb_build_object('id',dd.id,'name',dd.name))
   FROM user_departments m JOIN departments dd ON dd.id=m.department_id
   WHERE m.user_id=u.id AND m.workspace_id='00000000-0000-4000-8000-000000000001' AND m.ended_at IS NULL),'[]') AS departments,
 COALESCE((SELECT jsonb_agg(year ORDER BY year) FROM user_service_years y WHERE y.user_id=u.id AND y.workspace_id='00000000-0000-4000-8000-000000000001' AND verification_status='verified'),'[]') AS service_years,
 (SELECT count(*) FROM user_service_years y WHERE y.user_id=u.id AND y.workspace_id='00000000-0000-4000-8000-000000000001' AND verification_status='verified') AS verified_years,
 COALESCE((SELECT jsonb_agg(s.name) FROM user_skills us JOIN skills s ON s.id=us.skill_id WHERE us.user_id=u.id),'[]') AS skills,
 COALESCE((SELECT jsonb_object_agg(f.key,pfv.value_json) FROM profile_field_definitions f JOIN profile_field_values pfv ON pfv.definition_id=f.id WHERE pfv.user_id=u.id AND f.workspace_id='00000000-0000-4000-8000-000000000001' AND f.active AND f.show_on_people_page),'{}') AS profile_fields
 FROM users u LEFT JOIN personnel_levels l ON l.id=u.personnel_level_id LEFT JOIN departments d ON d.id=u.primary_department_id;

-- The same person can have different status, levels, and teams in each workspace.
CREATE VIEW workspace_people_directory AS
 SELECT m.workspace_id,u.id,u.myfwa_id,u.display_name,m.status,m.primary_department_id,m.personnel_level_id,
 m.volunteer_eligible,u.created_at,u.updated_at,l.label AS level,l.rank,d.name AS department,
 COALESCE((SELECT jsonb_agg(jsonb_build_object('id',dd.id,'name',dd.name) ORDER BY dd.name,dd.id)
   FROM user_departments membership JOIN departments dd ON dd.id=membership.department_id
   WHERE membership.user_id=u.id AND membership.workspace_id=m.workspace_id AND membership.ended_at IS NULL),'[]') AS departments,
 COALESCE((SELECT jsonb_agg(year ORDER BY year) FROM user_service_years y WHERE y.user_id=u.id AND y.workspace_id=m.workspace_id AND verification_status='verified'),'[]') AS service_years,
 (SELECT count(*) FROM user_service_years y WHERE y.user_id=u.id AND y.workspace_id=m.workspace_id AND verification_status='verified') AS verified_years,
 COALESCE((SELECT jsonb_agg(s.name) FROM user_skills us JOIN skills s ON s.id=us.skill_id WHERE us.user_id=u.id),'[]') AS skills,
 COALESCE((SELECT jsonb_object_agg(f.key,pfv.value_json) FROM profile_field_definitions f JOIN profile_field_values pfv ON pfv.definition_id=f.id WHERE pfv.user_id=u.id AND f.workspace_id=m.workspace_id AND f.active AND f.show_on_people_page),'{}') AS profile_fields
 FROM workspace_memberships m JOIN users u ON u.id=m.user_id
 LEFT JOIN personnel_levels l ON l.id=m.personnel_level_id AND l.workspace_id=m.workspace_id
 LEFT JOIN departments d ON d.id=m.primary_department_id AND d.workspace_id=m.workspace_id;

-- Legacy callers still operate only in the original workspace until converted.
CREATE OR REPLACE FUNCTION applicable_term(term uuid, person uuid)
RETURNS boolean LANGUAGE sql STABLE AS $$
 SELECT applicable_workspace_term(term,person,'00000000-0000-4000-8000-000000000001')
$$;

-- Workspace HR can assign workspace roles, but system administration is stored
-- separately and can never be granted through this operation.
CREATE FUNCTION set_workspace_role(actor uuid, workspace uuid, member uuid, new_role text)
RETURNS void LANGUAGE plpgsql AS $$
DECLARE
 previous_role text;
BEGIN
 IF new_role NOT IN ('member', 'hr') OR new_role IS NULL THEN
   RAISE EXCEPTION 'Invalid workspace role' USING ERRCODE = '22023';
 END IF;
 IF NOT has_workspace_permission(actor, workspace, 'workspace.roles.manage', NULL) THEN
   RAISE EXCEPTION 'Not authorized to manage workspace roles' USING ERRCODE = '42501';
 END IF;
 SELECT role INTO previous_role FROM workspace_memberships
 WHERE workspace_id=workspace AND user_id=member FOR UPDATE;
 IF NOT FOUND THEN
   RAISE EXCEPTION 'Workspace member not found' USING ERRCODE = 'P0002';
 END IF;
 IF previous_role <> new_role THEN
   UPDATE workspace_memberships SET role=new_role
   WHERE workspace_id=workspace AND user_id=member;
   INSERT INTO audit_events(workspace_id,actor_user_id,action,resource_type,resource_id,scope_json,before_json,after_json)
   VALUES(workspace,actor,'workspace.role_changed','user',member,jsonb_build_object('workspace_id',workspace),
          jsonb_build_object('role',previous_role),jsonb_build_object('role',new_role));
 END IF;
END
$$;

-- Copies are deliberately authorized at both ends. A system administrator has
-- global access; other callers must be HR in each workspace.
CREATE FUNCTION can_copy_between_workspaces(actor uuid, source_workspace uuid, target_workspace uuid)
RETURNS boolean LANGUAGE sql STABLE AS $$
 SELECT source_workspace <> target_workspace
   AND has_workspace_permission(actor, source_workspace, 'workspace.roles.manage', NULL)
   AND has_workspace_permission(actor, target_workspace, 'workspace.roles.manage', NULL)
$$;

-- Sharing adds a membership to the existing identity. Employment, department,
-- volunteer eligibility, and role start empty in the destination workspace.
CREATE FUNCTION share_workspace_person(actor uuid, source_workspace uuid, target_workspace uuid, person uuid)
RETURNS boolean LANGUAGE plpgsql AS $$
DECLARE
 added integer;
BEGIN
 IF NOT COALESCE(can_copy_between_workspaces(actor, source_workspace, target_workspace), false) THEN
   RAISE EXCEPTION 'Not authorized to share between workspaces' USING ERRCODE = '42501';
 END IF;
 IF NOT EXISTS(SELECT 1 FROM workspace_memberships WHERE workspace_id=source_workspace AND user_id=person) THEN
   RAISE EXCEPTION 'Person not found in source workspace' USING ERRCODE = 'P0002';
 END IF;
 INSERT INTO workspace_memberships(workspace_id,user_id)
 VALUES(target_workspace,person) ON CONFLICT DO NOTHING;
 GET DIAGNOSTICS added = ROW_COUNT;
 IF added=1 THEN
   INSERT INTO audit_events(workspace_id,actor_user_id,action,resource_type,resource_id,scope_json,after_json)
   VALUES(target_workspace,actor,'workspace.person_shared','user',person,
          jsonb_build_object('workspace_id',target_workspace),
          jsonb_build_object('source_workspace_id',source_workspace));
 END IF;
 RETURN added=1;
END
$$;

-- A copied policy is a new, unpublished draft. Signatures and publication
-- history are evidence belonging to the original policy and never move with it.
CREATE FUNCTION copy_workspace_policy(
 actor uuid, source_workspace uuid, target_workspace uuid, source_term uuid, source_version uuid
) RETURNS uuid LANGUAGE plpgsql AS $$
DECLARE
 new_term uuid;
 new_version uuid;
BEGIN
 IF NOT COALESCE(can_copy_between_workspaces(actor, source_workspace, target_workspace), false) THEN
   RAISE EXCEPTION 'Not authorized to copy between workspaces' USING ERRCODE = '42501';
 END IF;
 -- Hold the selected version stable until both the draft and audit entry exist.
 PERFORM 1 FROM terms t JOIN term_versions v ON v.term_id=t.id
 WHERE t.id=source_term AND t.workspace_id=source_workspace AND v.id=source_version
 FOR SHARE OF t,v;
 IF NOT FOUND THEN
   RAISE EXCEPTION 'Policy version not found in source workspace' USING ERRCODE = 'P0002';
 END IF;
 INSERT INTO terms(workspace_id,title,audience,minimum_personnel_rank,requires_volunteer,created_by)
 SELECT target_workspace,title,audience,minimum_personnel_rank,requires_volunteer,actor
 FROM terms WHERE id=source_term RETURNING id INTO new_term;
 INSERT INTO term_versions(term_id,version_number,body_markdown,body_sha256,form_schema_json)
 SELECT new_term,1,body_markdown,body_sha256,form_schema_json
 FROM term_versions WHERE id=source_version RETURNING id INTO new_version;
 INSERT INTO audit_events(workspace_id,actor_user_id,action,resource_type,resource_id,scope_json,after_json)
 VALUES(target_workspace,actor,'workspace.policy_copied','term',new_term,
        jsonb_build_object('workspace_id',target_workspace),
        jsonb_build_object('source_workspace_id',source_workspace,'source_term_id',source_term,
                           'source_version_id',source_version,'version_id',new_version));
 RETURN new_term;
END
$$;

-- Every source department needs an explicit destination mapping. Assignments
-- only carry over for people who already belong to the target workspace.
CREATE FUNCTION copy_workspace_schedule(
 actor uuid, source_workspace uuid, target_workspace uuid, source_event uuid,
 target_event uuid, department_map jsonb, offset_seconds integer DEFAULT 0
) RETURNS jsonb LANGUAGE plpgsql AS $$
DECLARE
 source_shift record;
 new_shift uuid;
 copied_shifts integer := 0;
 copied_assignments integer := 0;
 assignment_count integer;
 skipped_assignments integer := 0;
BEGIN
 IF NOT COALESCE(can_copy_between_workspaces(actor, source_workspace, target_workspace), false) THEN
   RAISE EXCEPTION 'Not authorized to copy between workspaces' USING ERRCODE = '42501';
 END IF;
 IF jsonb_typeof(department_map) IS DISTINCT FROM 'object' OR offset_seconds IS NULL THEN
   RAISE EXCEPTION 'A department map and time offset are required' USING ERRCODE = '22023';
 END IF;
 IF NOT EXISTS(SELECT 1 FROM event_editions WHERE id=source_event AND workspace_id=source_workspace)
    OR NOT EXISTS(SELECT 1 FROM event_editions WHERE id=target_event AND workspace_id=target_workspace) THEN
   RAISE EXCEPTION 'Event not found in its workspace' USING ERRCODE = 'P0002';
 END IF;
 IF EXISTS (
   SELECT 1 FROM event_shifts s
   WHERE s.workspace_id=source_workspace AND s.event_edition_id=source_event
     AND NOT EXISTS (
       SELECT 1 FROM departments d
       WHERE d.workspace_id=target_workspace AND d.active
         AND d.id::text=department_map->>s.department_id::text
     )
 ) THEN
   RAISE EXCEPTION 'Map every source department to an active target department' USING ERRCODE = '22023';
 END IF;
 FOR source_shift IN
   SELECT s.*,d.id AS target_department
   FROM event_shifts s JOIN departments d
     ON d.workspace_id=target_workspace AND d.id::text=department_map->>s.department_id::text
   WHERE s.workspace_id=source_workspace AND s.event_edition_id=source_event
 LOOP
   INSERT INTO event_shifts(workspace_id,event_edition_id,department_id,title,starts_at,ends_at,location_label,slots,created_by_user_id)
   VALUES(target_workspace,target_event,source_shift.target_department,source_shift.title,
          source_shift.starts_at + make_interval(secs => offset_seconds),
          source_shift.ends_at + make_interval(secs => offset_seconds),
          source_shift.location_label,source_shift.slots,actor)
   RETURNING id INTO new_shift;
   INSERT INTO event_shift_assignments(shift_id,user_id,assigned_by_user_id)
   SELECT new_shift,a.user_id,actor FROM event_shift_assignments a
   JOIN workspace_memberships m ON m.user_id=a.user_id AND m.workspace_id=target_workspace AND m.status='active'
   JOIN users u ON u.id=a.user_id AND u.status='active'
   WHERE a.shift_id=source_shift.id AND (m.personnel_level_id IS NOT NULL OR m.volunteer_eligible);
   GET DIAGNOSTICS assignment_count = ROW_COUNT;
   copied_assignments := copied_assignments + assignment_count;
   skipped_assignments := skipped_assignments +
     (SELECT count(*) FROM event_shift_assignments WHERE shift_id=source_shift.id) - assignment_count;
   copied_shifts := copied_shifts + 1;
 END LOOP;
 INSERT INTO audit_events(workspace_id,actor_user_id,action,resource_type,resource_id,scope_json,after_json)
 VALUES(target_workspace,actor,'workspace.schedule_copied','event',target_event,
        jsonb_build_object('workspace_id',target_workspace),
        jsonb_build_object('source_workspace_id',source_workspace,'source_event_id',source_event,
                           'shifts',copied_shifts,'assignments',copied_assignments,
                           'skipped_assignments',skipped_assignments));
 RETURN jsonb_build_object('shifts',copied_shifts,'assignments',copied_assignments,
                           'skipped_assignments',skipped_assignments);
END
$$;
