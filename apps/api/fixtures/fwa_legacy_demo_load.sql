-- Fictional load data for the existing development demo before workspace migration.
-- This is additive and repeatable; never run it on a production database.
BEGIN;
DO $$
DECLARE
    existing_people integer;
    needed integer;
    staff_level uuid;
    second_sys uuid;
BEGIN
    IF NOT EXISTS (SELECT 1 FROM users WHERE email='dev.hr@purrsonnel.local' AND dev_identity)
       OR NOT EXISTS (SELECT 1 FROM users WHERE email='dev.sys@purrsonnel.local' AND dev_identity) THEN
        RAISE EXCEPTION 'This fixture requires the built-in development identities';
    END IF;
    SELECT id INTO staff_level FROM personnel_levels WHERE slug='staff';
    IF staff_level IS NULL THEN RAISE EXCEPTION 'The development staff level is required'; END IF;

    INSERT INTO divisions(name) SELECT name FROM unnest(ARRAY[
      'Attendee Experience','Programming and Events','Gaming','Vendor Experience','Safety',
      'Operations','Community','Technology','Production','Creative and Communications'
    ]) name ON CONFLICT DO NOTHING;

    INSERT INTO departments(name,slug,division_id)
    SELECT areas.name,areas.slug,d.id FROM (VALUES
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
    JOIN divisions d ON d.name=areas.division_name
    ON CONFLICT DO NOTHING;

    SELECT count(*) INTO existing_people FROM users
    WHERE COALESCE(email,'') NOT LIKE 'load.fwa.%@example.invalid';
    needed := GREATEST(0,500-existing_people);
    IF needed < 40 THEN RAISE EXCEPTION 'Not enough fixture slots for the requested shared people'; END IF;
    INSERT INTO users(myfwa_id,email,display_name,status,personnel_level_id,dev_identity)
    SELECT 'LOAD-FWA-'||lpad(n::text,4,'0'),'load.fwa.'||lpad(n::text,4,'0')||'@example.invalid',
      CASE WHEN n=1 THEN 'Test System Administrator 2' ELSE 'Test Staff '||lpad(n::text,4,'0') END,
      'active',CASE WHEN n=1 THEN NULL ELSE staff_level END,true
    FROM generate_series(1,needed) n ON CONFLICT(email) DO NOTHING;

    SELECT id INTO second_sys FROM users WHERE email='load.fwa.0001@example.invalid' AND dev_identity;
    IF second_sys IS NULL THEN RAISE EXCEPTION 'The fictional system administrator was not created'; END IF;
    INSERT INTO permission_grants(user_id,permission,scope_type)
    SELECT second_sys,'settings.manage','global'
    WHERE NOT EXISTS(SELECT 1 FROM permission_grants WHERE user_id=second_sys AND permission='settings.manage' AND scope_type='global');

    WITH ranked_departments AS (
      SELECT id,row_number() OVER (ORDER BY name,id)-1 AS n,count(*) OVER () AS total
      FROM departments WHERE active
    ), assignments AS (
      SELECT u.id,d.id AS department_id FROM users u
      JOIN ranked_departments d ON d.n=(substring(u.email FROM 'load\.fwa\.([0-9]+)@')::integer-1)%d.total
      WHERE u.email LIKE 'load.fwa.%@example.invalid' AND u.personnel_level_id IS NOT NULL
    )
    INSERT INTO user_departments(user_id,department_id,is_primary)
    SELECT id,department_id,true FROM assignments ON CONFLICT DO NOTHING;
    UPDATE users u SET primary_department_id=d.department_id
    FROM user_departments d
    WHERE d.user_id=u.id AND d.is_primary AND d.ended_at IS NULL
      AND u.email LIKE 'load.fwa.%@example.invalid' AND u.primary_department_id IS NULL;
END $$;
COMMIT;
