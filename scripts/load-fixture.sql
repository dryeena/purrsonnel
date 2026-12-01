-- Fictional test identities and sessions. Run only in docker-compose.load.yml.
BEGIN;
INSERT INTO users(display_name,email,status,dev_identity,myfwa_id,personnel_level_id,volunteer_eligible)
SELECT 'Soak Person ' || n, 'soak.' || n || '@example.invalid', 'active', false,
       'SOAK-' || n, CASE WHEN n%2=0 THEN l.id ELSE NULL END, n%2=1
FROM generate_series(1,1000) n
CROSS JOIN (SELECT id FROM personnel_levels WHERE workspace_id='00000000-0000-4000-8000-000000000001' AND slug='staff') l
ON CONFLICT(email) DO NOTHING;
INSERT INTO workspace_memberships(workspace_id,user_id,status,personnel_level_id,volunteer_eligible)
SELECT '00000000-0000-4000-8000-000000000001',id,'active',personnel_level_id,volunteer_eligible
FROM users WHERE email LIKE 'soak.%@example.invalid'
ON CONFLICT(workspace_id,user_id) DO NOTHING;
INSERT INTO sessions(token_hash,user_id,csrf_token,expires_at)
SELECT encode(digest('soak-' || substring(email FROM 'soak\.([0-9]+)@'), 'sha256'),'hex'),
       id,'load-only',now()+interval '2 hours'
FROM users WHERE email LIKE 'soak.%@example.invalid'
ON CONFLICT(token_hash) DO UPDATE SET expires_at=EXCLUDED.expires_at;
DO $$
BEGIN
  IF (SELECT count(*) FROM workspace_memberships m JOIN users u ON u.id=m.user_id WHERE u.email LIKE 'soak.%@example.invalid' AND m.personnel_level_id IS NOT NULL AND NOT m.volunteer_eligible) <> 500
     OR (SELECT count(*) FROM workspace_memberships m JOIN users u ON u.id=m.user_id WHERE u.email LIKE 'soak.%@example.invalid' AND m.personnel_level_id IS NULL AND m.volunteer_eligible) <> 500 THEN
    RAISE EXCEPTION 'Expected exactly 500 fictional staff and 500 fictional volunteers';
  END IF;
END
$$;
COMMIT;
