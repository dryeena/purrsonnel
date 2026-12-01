-- The public operator contact is global because the signing key is shared by
-- all workspaces. Private VAPID material remains in the server environment.
CREATE TABLE push_operator_settings (
  singleton boolean PRIMARY KEY DEFAULT true CHECK(singleton),
  subject text NOT NULL CHECK(length(subject) BETWEEN 8 AND 500),
  updated_at timestamptz NOT NULL DEFAULT now(),
  updated_by uuid REFERENCES users(id)
);
