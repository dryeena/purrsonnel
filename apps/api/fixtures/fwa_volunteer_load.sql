-- Fictional FWA volunteers, separate from staff. Safe to run repeatedly.
-- Use only with the development demo database.
BEGIN;
DO $$
DECLARE
  fwa constant uuid := '00000000-0000-4000-8000-000000000001';
BEGIN
  IF NOT EXISTS (SELECT 1 FROM workspaces WHERE id=fwa AND name='FWA') THEN
    RAISE EXCEPTION 'The FWA development workspace is required';
  END IF;

  INSERT INTO users(myfwa_id,email,display_name,status,volunteer_eligible,dev_identity)
  SELECT 'LOAD-VOLUNTEER-'||lpad(n::text,4,'0'),
         'load.volunteer.'||lpad(n::text,4,'0')||'@example.invalid',
         'Test Volunteer '||lpad(n::text,4,'0'),'active',true,true
  FROM generate_series(1,798) n
  ON CONFLICT(email) DO NOTHING;

  -- Never convert an existing staff member into a volunteer on a rerun.
  INSERT INTO workspace_memberships(workspace_id,user_id,status,volunteer_eligible)
  SELECT fwa,id,'active',true FROM users
  WHERE email LIKE 'load.volunteer.%@example.invalid' AND dev_identity
    AND personnel_level_id IS NULL AND volunteer_eligible
  ON CONFLICT(workspace_id,user_id) DO NOTHING;
END
$$;
COMMIT;
