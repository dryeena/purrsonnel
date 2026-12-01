-- Development-only load fixture. Names and identities below are fictional.
-- FWA areas are based on https://furryweekend.com/about/team/,
-- https://furryweekend.com/FWA2026_Map_Web.pdf, and
-- https://furryweekend.com/policies/vendor-hall-policy/.
-- NYFF is described at https://newyearsfurryfestival.com/.
-- Run only after the workspace migration and the built-in development seed.
BEGIN;
DO $$
DECLARE
 fwa constant uuid := '00000000-0000-4000-8000-000000000001';
 nyff uuid;
 hr uuid;
 first_sys uuid;
 second_sys uuid;
 fwa_level uuid;
 nyff_level uuid;
 existing_people integer;
 needed integer;
BEGIN
 SELECT id INTO hr FROM users WHERE email='dev.hr@purrsonnel.local' AND dev_identity;
 SELECT id INTO first_sys FROM users WHERE email='dev.sys@purrsonnel.local' AND dev_identity;
 SELECT id INTO fwa_level FROM personnel_levels WHERE workspace_id=fwa AND slug='staff';
 IF hr IS NULL OR first_sys IS NULL OR fwa_level IS NULL THEN
   RAISE EXCEPTION 'The built-in development seed is required before loading fictional data';
 END IF;

 INSERT INTO workspaces(name) VALUES('NYFF') ON CONFLICT DO NOTHING;
 SELECT id INTO nyff FROM workspaces WHERE lower(trim(name))='nyff';
 IF nyff IS NULL OR nyff=fwa THEN RAISE EXCEPTION 'Unable to select the NYFF workspace'; END IF;

 INSERT INTO divisions(workspace_id,name) SELECT fwa,name FROM unnest(ARRAY[
   'Attendee Experience','Programming and Events','Gaming','Vendor Experience','Safety',
   'Operations','Community','Technology','Production','Creative and Communications'
 ]) name ON CONFLICT(workspace_id,name) DO NOTHING;

 INSERT INTO departments(workspace_id,name,slug,division_id)
 SELECT fwa,areas.name,areas.slug,d.id FROM (VALUES
   ('Registration','registration','Attendee Experience'),
   ('Accessibility Registration','accessibility-registration','Attendee Experience'),
   ('Guest Services','guest-services','Attendee Experience'),
   ('Hotels','hotels','Attendee Experience'),
   ('Programming','programming','Programming and Events'),
   ('Panels and Workshops','panels-and-workshops','Programming and Events'),
   ('Special Events','special-events','Programming and Events'),
   ('Main Stage','main-stage','Programming and Events'),
   ('Gaming','gaming','Gaming'),
   ('Video Gaming','video-gaming','Gaming'),
   ('Board Gaming','board-gaming','Gaming'),
   ('Gaming Tournaments','gaming-tournaments','Gaming'),
   ('Vendor Hall','vendor-hall','Vendor Experience'),
   ('Dealers Den','dealers-den','Vendor Experience'),
   ('Bazaar','bazaar','Vendor Experience'),
   ('Commissioners Corner','commissioners-corner','Vendor Experience'),
   ('Mature Market','mature-market','Vendor Experience'),
   ('Safety Operations','safety-operations','Safety'),
   ('Safety Operations Courtland','safety-courtland','Safety'),
   ('Safety Operations Marriott','safety-marriott','Safety'),
   ('Safety Operations Hilton','safety-hilton','Safety'),
   ('Safety Operations Hyatt','safety-hyatt','Safety'),
   ('Safety Special Operations','safety-special','Safety'),
   ('Event Medical','event-medical','Safety'),
   ('Operations','operations','Operations'),
   ('Event Operations','event-operations','Operations'),
   ('People Movement and Circulation','people-movement','Operations'),
   ('Con Store','con-store','Operations'),
   ('Community','community','Community'),
   ('Volunteer Coordination','volunteer-coordination','Community'),
   ('Technology','technology','Technology'),
   ('Technical Productions','technical-productions','Production'),
   ('Production','production','Production'),
   ('Creative','creative','Creative and Communications'),
   ('Marketing and Communications','marketing-communications','Creative and Communications'),
   ('Development','development','Creative and Communications'),
   ('Human Resources','human-resources','Community')
 ) AS areas(name,slug,division_name)
 JOIN divisions d ON d.workspace_id=fwa AND d.name=areas.division_name
 ON CONFLICT(workspace_id,name) DO NOTHING;

 -- Existing people remain untouched; generated emails are reserved for this fixture.
 SELECT count(*) INTO existing_people FROM workspace_memberships m JOIN users u ON u.id=m.user_id
 WHERE m.workspace_id=fwa AND COALESCE(u.email,'') NOT LIKE 'load.fwa.%@example.invalid'
   AND COALESCE(u.email,'') NOT LIKE 'load.volunteer.%@example.invalid';
 needed := GREATEST(0,500-existing_people);
 IF needed<40 THEN RAISE EXCEPTION 'Not enough fixture slots to establish the requested shared people'; END IF;
 INSERT INTO users(myfwa_id,email,display_name,status,personnel_level_id,dev_identity)
 SELECT 'LOAD-FWA-'||lpad(n::text,4,'0'), 'load.fwa.'||lpad(n::text,4,'0')||'@example.invalid',
        CASE WHEN n=1 THEN 'Test System Administrator 2' ELSE 'Test Staff '||lpad(n::text,4,'0') END,
        'active',CASE WHEN n=1 THEN NULL ELSE fwa_level END,true
 FROM generate_series(1,needed) n ON CONFLICT(email) DO NOTHING;
 SELECT id INTO second_sys FROM users WHERE email='load.fwa.0001@example.invalid' AND dev_identity;
 IF second_sys IS NULL THEN RAISE EXCEPTION 'Second fictional system administrator was not created'; END IF;
 INSERT INTO system_administrators(user_id) VALUES(first_sys),(second_sys) ON CONFLICT DO NOTHING;

 INSERT INTO workspace_memberships(workspace_id,user_id,personnel_level_id,status)
 SELECT fwa,id,personnel_level_id,'active' FROM users WHERE email LIKE 'load.fwa.%@example.invalid'
 ON CONFLICT DO NOTHING;
 WITH ranked_departments AS (
   SELECT id,row_number() OVER (ORDER BY name,id)-1 AS n,count(*) OVER () AS total
   FROM departments WHERE workspace_id=fwa AND active
 ), assignments AS (
   SELECT u.id,d.id AS department_id FROM users u
   JOIN ranked_departments d ON d.n=(substring(u.email FROM 'load\.fwa\.([0-9]+)@')::integer-1)%d.total
   WHERE u.email LIKE 'load.fwa.%@example.invalid' AND u.personnel_level_id IS NOT NULL
 )
 INSERT INTO user_departments(workspace_id,user_id,department_id,is_primary)
 SELECT fwa,id,department_id,true FROM assignments ON CONFLICT DO NOTHING;
 UPDATE workspace_memberships m SET primary_department_id=d.department_id
 FROM user_departments d JOIN users u ON u.id=d.user_id
 WHERE m.workspace_id=fwa AND m.user_id=d.user_id AND d.workspace_id=fwa AND d.is_primary AND d.ended_at IS NULL
   AND u.email LIKE 'load.fwa.%@example.invalid' AND m.primary_department_id IS NULL;
 UPDATE users u SET primary_department_id=m.primary_department_id
 FROM workspace_memberships m WHERE m.workspace_id=fwa AND m.user_id=u.id
   AND u.email LIKE 'load.fwa.%@example.invalid' AND u.primary_department_id IS NULL;

 INSERT INTO personnel_levels(workspace_id,slug,label,rank) VALUES(nyff,'staff','Staff',10)
 ON CONFLICT(workspace_id,slug) DO NOTHING;
 SELECT id INTO nyff_level FROM personnel_levels WHERE workspace_id=nyff AND slug='staff';
 INSERT INTO divisions(workspace_id,name) VALUES(nyff,'Event Operations'),(nyff,'Programming'),(nyff,'Community')
 ON CONFLICT(workspace_id,name) DO NOTHING;
 INSERT INTO departments(workspace_id,name,slug,division_id)
 SELECT nyff,areas.name,areas.slug,d.id FROM (VALUES
   ('Registration','registration','Event Operations'),('Safety','safety','Event Operations'),
   ('Hotels','hotels','Event Operations'),('Production','production','Programming'),
   ('Stage and Music','stage-and-music','Programming'),('Pool Events','pool-events','Programming'),
   ('Gaming','gaming','Programming'),('Community','community','Community'),
   ('Guest Services','guest-services','Community'),('Human Resources','human-resources','Community')
 ) areas(name,slug,division_name) JOIN divisions d ON d.workspace_id=nyff AND d.name=areas.division_name
 ON CONFLICT(workspace_id,name) DO NOTHING;

 INSERT INTO users(myfwa_id,email,display_name,status,dev_identity)
 SELECT 'LOAD-NYFF-'||lpad(n::text,4,'0'),'load.nyff.'||lpad(n::text,4,'0')||'@example.invalid',
        'Test NYFF Staff '||lpad(n::text,4,'0'),'active',true
 FROM generate_series(1,10) n ON CONFLICT(email) DO NOTHING;
 INSERT INTO workspace_memberships(workspace_id,user_id,personnel_level_id,role)
 SELECT nyff,u.id,nyff_level,CASE WHEN u.id=hr THEN 'hr' ELSE 'member' END FROM users u
 WHERE u.id=hr OR u.email LIKE 'load.nyff.%@example.invalid'
    OR (u.email LIKE 'load.fwa.%@example.invalid' AND substring(u.email FROM 'load\.fwa\.([0-9]+)@')::integer BETWEEN 2 AND 40)
 ON CONFLICT DO NOTHING;
 UPDATE workspace_memberships SET role='hr' WHERE workspace_id=nyff AND user_id=hr;
 WITH ranked_departments AS (
   SELECT id,row_number() OVER (ORDER BY name,id)-1 AS n,count(*) OVER () AS total
   FROM departments WHERE workspace_id=nyff AND active
 ), ranked_people AS (
   SELECT m.user_id,row_number() OVER (ORDER BY u.email,u.id)-1 AS n
   FROM workspace_memberships m JOIN users u ON u.id=m.user_id
   WHERE m.workspace_id=nyff AND (u.id=hr OR u.email LIKE 'load.nyff.%@example.invalid'
     OR (u.email LIKE 'load.fwa.%@example.invalid' AND substring(u.email FROM 'load\.fwa\.([0-9]+)@')::integer BETWEEN 2 AND 40))
     AND NOT EXISTS(SELECT 1 FROM user_departments existing WHERE existing.workspace_id=nyff AND existing.user_id=u.id AND existing.ended_at IS NULL)
 )
 INSERT INTO user_departments(workspace_id,user_id,department_id,is_primary)
 SELECT nyff,p.user_id,d.id,true FROM ranked_people p JOIN ranked_departments d ON d.n=p.n%d.total
 ON CONFLICT DO NOTHING;
 UPDATE workspace_memberships m SET primary_department_id=d.department_id
 FROM user_departments d WHERE m.workspace_id=nyff AND d.workspace_id=nyff AND d.user_id=m.user_id
   AND d.is_primary AND d.ended_at IS NULL AND m.primary_department_id IS NULL;
 INSERT INTO event_editions(workspace_id,name,year,starts_at,ends_at)
 SELECT nyff,'New Years Furry Festival',2026,'2026-12-30 00:00 America/New_York','2027-01-01 23:59 America/New_York'
 WHERE NOT EXISTS(SELECT 1 FROM event_editions WHERE workspace_id=nyff AND name='New Years Furry Festival' AND year=2026);
END
$$;
COMMIT;
