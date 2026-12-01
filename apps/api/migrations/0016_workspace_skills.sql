-- Skills belong to the workspace where they were created. Existing skills and
-- their assignments remain in FWA; a shared person can have different skills
-- in another workspace without exposing either organization's records.
ALTER TABLE skills ADD COLUMN workspace_id uuid NOT NULL DEFAULT '00000000-0000-4000-8000-000000000001' REFERENCES workspaces(id);
ALTER TABLE skills DROP CONSTRAINT skills_name_key;
CREATE UNIQUE INDEX skills_workspace_name ON skills(workspace_id,name);

CREATE OR REPLACE VIEW people_directory AS
 SELECT u.id,u.myfwa_id,u.display_name,u.status,u.primary_department_id,u.personnel_level_id,
 u.volunteer_eligible,u.created_at,u.updated_at,l.label AS level,l.rank,d.name AS department,
 COALESCE((SELECT jsonb_agg(jsonb_build_object('id',dd.id,'name',dd.name))
   FROM user_departments m JOIN departments dd ON dd.id=m.department_id
   WHERE m.user_id=u.id AND m.workspace_id='00000000-0000-4000-8000-000000000001' AND m.ended_at IS NULL),'[]') AS departments,
 COALESCE((SELECT jsonb_agg(year ORDER BY year) FROM user_service_years y WHERE y.user_id=u.id AND y.workspace_id='00000000-0000-4000-8000-000000000001' AND verification_status='verified'),'[]') AS service_years,
 (SELECT count(*) FROM user_service_years y WHERE y.user_id=u.id AND y.workspace_id='00000000-0000-4000-8000-000000000001' AND verification_status='verified') AS verified_years,
 COALESCE((SELECT jsonb_agg(s.name) FROM user_skills us JOIN skills s ON s.id=us.skill_id WHERE us.user_id=u.id AND s.workspace_id='00000000-0000-4000-8000-000000000001'),'[]') AS skills,
 COALESCE((SELECT jsonb_object_agg(f.key,pfv.value_json) FROM profile_field_definitions f JOIN profile_field_values pfv ON pfv.definition_id=f.id WHERE pfv.user_id=u.id AND f.workspace_id='00000000-0000-4000-8000-000000000001' AND f.active AND f.show_on_people_page),'{}') AS profile_fields
 FROM users u LEFT JOIN personnel_levels l ON l.id=u.personnel_level_id LEFT JOIN departments d ON d.id=u.primary_department_id;

CREATE OR REPLACE VIEW workspace_people_directory AS
 SELECT m.workspace_id,u.id,u.myfwa_id,u.display_name,m.status,m.primary_department_id,m.personnel_level_id,
 m.volunteer_eligible,u.created_at,u.updated_at,l.label AS level,l.rank,d.name AS department,
 COALESCE((SELECT jsonb_agg(jsonb_build_object('id',dd.id,'name',dd.name) ORDER BY dd.name,dd.id)
   FROM user_departments membership JOIN departments dd ON dd.id=membership.department_id
   WHERE membership.user_id=u.id AND membership.workspace_id=m.workspace_id AND membership.ended_at IS NULL),'[]') AS departments,
 COALESCE((SELECT jsonb_agg(year ORDER BY year) FROM user_service_years y WHERE y.user_id=u.id AND y.workspace_id=m.workspace_id AND verification_status='verified'),'[]') AS service_years,
 (SELECT count(*) FROM user_service_years y WHERE y.user_id=u.id AND y.workspace_id=m.workspace_id AND verification_status='verified') AS verified_years,
 COALESCE((SELECT jsonb_agg(s.name) FROM user_skills us JOIN skills s ON s.id=us.skill_id WHERE us.user_id=u.id AND s.workspace_id=m.workspace_id),'[]') AS skills,
 COALESCE((SELECT jsonb_object_agg(f.key,pfv.value_json) FROM profile_field_definitions f JOIN profile_field_values pfv ON pfv.definition_id=f.id WHERE pfv.user_id=u.id AND f.workspace_id=m.workspace_id AND f.active AND f.show_on_people_page),'{}') AS profile_fields
 FROM workspace_memberships m JOIN users u ON u.id=m.user_id
 LEFT JOIN personnel_levels l ON l.id=m.personnel_level_id AND l.workspace_id=m.workspace_id
 LEFT JOIN departments d ON d.id=m.primary_department_id AND d.workspace_id=m.workspace_id;
