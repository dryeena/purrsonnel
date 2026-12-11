-- Workspace HR can require individual advance authorization for hiring actions.
CREATE TABLE hiring_approval_settings (
 workspace_id uuid PRIMARY KEY REFERENCES workspaces(id),
 require_interview_approval boolean NOT NULL DEFAULT false,
 require_hiring_approval boolean NOT NULL DEFAULT false
);
INSERT INTO hiring_approval_settings(workspace_id) SELECT id FROM workspaces;
CREATE FUNCTION initialize_hiring_approval_settings() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
 INSERT INTO hiring_approval_settings(workspace_id) VALUES(NEW.id);
 RETURN NEW;
END $$;
CREATE TRIGGER workspace_hiring_approval_defaults AFTER INSERT ON workspaces
 FOR EACH ROW EXECUTE FUNCTION initialize_hiring_approval_settings();

CREATE TABLE hiring_lead_authorizations (
 workspace_id uuid NOT NULL REFERENCES workspaces(id),
 user_id uuid NOT NULL REFERENCES users(id),
 can_schedule_interviews boolean NOT NULL DEFAULT false,
 can_approve_applications boolean NOT NULL DEFAULT false,
 updated_by uuid NOT NULL REFERENCES users(id),
 updated_at timestamptz NOT NULL DEFAULT now(),
 PRIMARY KEY(workspace_id,user_id),
 FOREIGN KEY(workspace_id,user_id) REFERENCES workspace_memberships(workspace_id,user_id)
);
