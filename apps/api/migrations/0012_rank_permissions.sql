-- Ordinary permissions now come only from a workspace personnel rank.
-- System administrator and workspace HR authority remain separate.
DELETE FROM permission_grants WHERE permission <> 'settings.manage';

CREATE OR REPLACE FUNCTION has_workspace_permission(actor uuid, workspace uuid, capability text, dept uuid)
RETURNS boolean LANGUAGE sql STABLE AS $$
 SELECT EXISTS (
  SELECT 1 FROM workspaces w
  JOIN users u ON u.id=actor AND u.status='active'
  LEFT JOIN workspace_memberships m ON m.workspace_id=w.id AND m.user_id=u.id
  LEFT JOIN personnel_levels l ON l.id=m.personnel_level_id AND l.workspace_id=w.id AND l.active
  WHERE w.id=workspace AND w.active
   AND (dept IS NULL OR EXISTS (SELECT 1 FROM departments d WHERE d.id=dept AND d.workspace_id=workspace))
   AND (EXISTS (SELECT 1 FROM system_administrators s WHERE s.user_id=actor)
    OR (m.user_id IS NOT NULL AND m.status='active' AND capability <> 'settings.manage' AND (
      (m.role='hr' AND capability IN (
       'workspace.roles.manage','requests.send','people.read','people.edit','people.bulk_update',
       'organization.manage','terms.manage','terms.read_compliance','volunteer.time.submit',
       'volunteer.time.approve','volunteer.time.admin','positions.manage','applications.submit',
       'applications.review','interviews.manage','interviews.decide','interviews.finalize','audit.read'
      )) OR (capability <> 'workspace.roles.manage' AND EXISTS (
       SELECT 1 FROM workspace_permission_thresholds t
       WHERE t.workspace_id=workspace AND t.permission=capability AND l.rank>=t.minimum_rank
      ))
    )))
 )
$$;
