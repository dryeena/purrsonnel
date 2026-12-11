-- Leads may see acknowledgment status; signature evidence has its own HR gate.
INSERT INTO workspace_permission_thresholds(workspace_id,permission,minimum_rank,source)
SELECT l.workspace_id,'terms.read_compliance',l.rank,'lead_default'
FROM personnel_levels l
WHERE l.active AND lower(trim(l.slug))='lead'
  AND NOT EXISTS (SELECT 1 FROM workspace_permission_disabled d WHERE d.workspace_id=l.workspace_id AND d.permission='terms.read_compliance')
ON CONFLICT(workspace_id,permission) DO UPDATE
 SET minimum_rank=EXCLUDED.minimum_rank,source='lead_default'
 WHERE workspace_permission_thresholds.source IN ('hr_default','lead_default');

CREATE FUNCTION initialize_lead_compliance_threshold() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
 IF NEW.active AND lower(trim(NEW.slug))='lead' AND NOT EXISTS (
   SELECT 1 FROM workspace_permission_disabled WHERE workspace_id=NEW.workspace_id AND permission='terms.read_compliance'
 ) THEN
  INSERT INTO workspace_permission_thresholds(workspace_id,permission,minimum_rank,source)
  VALUES(NEW.workspace_id,'terms.read_compliance',NEW.rank,'lead_default')
  ON CONFLICT(workspace_id,permission) DO UPDATE SET minimum_rank=EXCLUDED.minimum_rank,source='lead_default'
   WHERE workspace_permission_thresholds.source IN ('hr_default','lead_default');
 END IF;
 RETURN NEW;
END $$;
CREATE TRIGGER lead_compliance_threshold_after_level AFTER INSERT OR UPDATE OF slug,rank,active ON personnel_levels
 FOR EACH ROW EXECUTE FUNCTION initialize_lead_compliance_threshold();
