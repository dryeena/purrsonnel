-- Fictional, repeatable showcase data. Run explicitly against a development database only.
-- Existing events, people, postings, and schedules are left intact.
BEGIN;
DO $$
DECLARE
  w record; d record; actor uuid; event_id uuid; v_template_id uuid; version_id uuid;
  staff_level uuid; post_id uuid; applicant_id uuid; shift_id uuid; interview_id uuid;
  first_day date; day_offset integer; block integer; n integer; suffix text; person_name text;
  names text[] := ARRAY['Alex Morgan','Jordan Rivera','Sam Carter','Taylor Kim','Riley Brooks','Casey Nguyen',
    'Jamie Parker','Avery Patel','Quinn Foster','Morgan Ellis','Skyler Reed','Peyton Diaz',
    'Cameron Wells','Rowan James','Drew Bennett','Finley Hayes','Emerson Clark','Parker Lee'];
BEGIN
  SELECT id INTO actor FROM users WHERE email='dev.hr@purrsonnel.local' AND dev_identity;
  IF actor IS NULL THEN RAISE EXCEPTION 'Development demo administrator not found'; END IF;
  FOR w IN SELECT id,name FROM workspaces WHERE name IN ('FWA','NYFF') LOOP
    suffix := lower(w.name);
    SELECT id INTO event_id FROM event_editions WHERE workspace_id=w.id AND active ORDER BY year DESC,id LIMIT 1;
    SELECT id INTO staff_level FROM personnel_levels WHERE workspace_id=w.id AND slug='staff';
    IF event_id IS NULL OR staff_level IS NULL THEN RAISE EXCEPTION 'Missing active event or staff level in %',w.name; END IF;
    SELECT id INTO v_template_id FROM form_templates WHERE workspace_id=w.id AND name='Showcase application';
    IF v_template_id IS NULL THEN
      INSERT INTO form_templates(workspace_id,name,created_by) VALUES(w.id,'Showcase application',actor) RETURNING id INTO v_template_id;
      INSERT INTO form_template_versions(template_id,version_number,schema_json) VALUES(v_template_id,1,
        '[{"key":"motivation","label":"What draws you to this team?","type":"text","required":true,"sensitive":false,"max_length":2000},{"key":"experience","label":"Tell us about your relevant experience.","type":"text","required":true,"sensitive":false,"max_length":2000},{"key":"availability","label":"When are you available?","type":"text","required":true,"sensitive":false,"max_length":2000}]'::jsonb);
    END IF;
    SELECT id INTO version_id FROM form_template_versions WHERE template_id=v_template_id ORDER BY version_number DESC LIMIT 1;
    FOR n IN 1..18 LOOP
      person_name := names[n];
      INSERT INTO users(myfwa_id,email,display_name,status,volunteer_eligible,dev_identity)
      VALUES('DEMO-'||upper(suffix)||'-'||lpad(n::text,3,'0'),'showcase.'||suffix||'.'||lpad(n::text,3,'0')||'@example.invalid',person_name,'active',true,true)
      ON CONFLICT(email) DO NOTHING;
      SELECT id INTO applicant_id FROM users WHERE email='showcase.'||suffix||'.'||lpad(n::text,3,'0')||'@example.invalid';
      INSERT INTO workspace_memberships(workspace_id,user_id,status,volunteer_eligible) VALUES(w.id,applicant_id,'active',true) ON CONFLICT DO NOTHING;
    END LOOP;
    -- FWA has no event dates, so show its fictional shifts in the current week.
    -- NYFF's configured event start drives the calendar when selected.
    SELECT COALESCE((starts_at AT TIME ZONE 'America/New_York')::date, date_trunc('week',current_date)::date + 4)
      INTO first_day FROM event_editions WHERE id=event_id;
    n := 0;
    FOR d IN SELECT id,name FROM departments WHERE workspace_id=w.id AND name IN
      ('Registration','Guest Services','Gaming','Programming','Panels and Workshops','Vendor Hall','Production','Stage and Music','Safety','Community')
      ORDER BY name LIMIT 6 LOOP
      n := n + 1;
      SELECT id INTO post_id FROM position_postings WHERE workspace_id=w.id AND title='Showcase: '||d.name||' team member';
      IF post_id IS NULL THEN
        INSERT INTO position_postings(workspace_id,title,department_id,personnel_level_id,description_markdown,status,created_by_user_id,hiring_owner_user_id,form_template_version_id,opened_at)
        VALUES(w.id,'Showcase: '||d.name||' team member',d.id,staff_level,
          'Join the '||d.name||' team to welcome attendees, coordinate with fellow staff, and help the event run smoothly. This is a fictional showcase posting.',
          'open',actor,actor,version_id,now()-interval '10 days') RETURNING id INTO post_id;
      END IF;
      FOR block IN 1..3 LOOP
        SELECT id INTO applicant_id FROM users WHERE email='showcase.'||suffix||'.'||lpad(((n-1)*3+block)::text,3,'0')||'@example.invalid';
        IF NOT EXISTS(SELECT 1 FROM applications WHERE position_posting_id=post_id AND applicant_user_id=applicant_id) THEN
          INSERT INTO applications(position_posting_id,applicant_user_id,submitted_myfwa_id,status,answers_json,submitted_at)
          SELECT post_id,id,myfwa_id,(ARRAY['submitted','screening','interviewing'])[block],
            jsonb_build_object('motivation','I enjoy creating a welcoming event and would love to help the '||d.name||' team.',
              'experience','I have helped with community events and enjoy working with a team.',
              'availability','Available throughout the event weekend.'), now()-make_interval(days => 12-n-block)
          FROM users WHERE id=applicant_id;
        END IF;
        IF block=3 AND NOT EXISTS(SELECT 1 FROM interviews i JOIN applications a ON a.id=i.application_id WHERE a.position_posting_id=post_id AND a.applicant_user_id=applicant_id) THEN
          INSERT INTO interviews(application_id,scheduled_start_at,scheduled_end_at,location_label,created_by)
          SELECT id,now()+make_interval(days => n),now()+make_interval(days => n,mins => 30),'Video call',actor
          FROM applications WHERE position_posting_id=post_id AND applicant_user_id=applicant_id RETURNING id INTO interview_id;
          INSERT INTO interview_participants(interview_id,interviewer_user_id,assigned_by_user_id,response) VALUES(interview_id,actor,actor,'pending');
        END IF;
      END LOOP;
      FOR day_offset IN 0..2 LOOP
        FOR block IN 0..1 LOOP
          IF NOT EXISTS(SELECT 1 FROM event_shifts WHERE workspace_id=w.id AND event_edition_id=event_id AND department_id=d.id
              AND title='Showcase: '||d.name||CASE WHEN block=0 THEN ' morning coverage' ELSE ' afternoon coverage' END
              AND (starts_at AT TIME ZONE 'America/New_York')::date=first_day+day_offset) THEN
            INSERT INTO event_shifts(workspace_id,event_edition_id,department_id,title,starts_at,ends_at,location_label,slots,created_by_user_id)
            VALUES(w.id,event_id,d.id,'Showcase: '||d.name||CASE WHEN block=0 THEN ' morning coverage' ELSE ' afternoon coverage' END,
              (first_day+day_offset+time '09:00' + make_interval(hours => block*4)) AT TIME ZONE 'America/New_York',
              (first_day+day_offset+time '13:00' + make_interval(hours => block*4)) AT TIME ZONE 'America/New_York',
              d.name||' desk',4,actor) RETURNING id INTO shift_id;
            INSERT INTO event_shift_assignments(shift_id,user_id,assigned_by_user_id)
            SELECT shift_id,m.user_id,actor FROM workspace_memberships m JOIN users u ON u.id=m.user_id
            WHERE m.workspace_id=w.id AND m.primary_department_id=d.id AND m.status='active' AND u.status='active' AND m.personnel_level_id IS NOT NULL
            ORDER BY u.display_name,u.id LIMIT 2 ON CONFLICT DO NOTHING;
          END IF;
        END LOOP;
      END LOOP;
    END LOOP;
  END LOOP;
END $$;
COMMIT;
